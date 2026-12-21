# DroidExtend Rust workspace (stage 16 · 3.2.2)

<p align="center"><a href="README.md">简体中文</a> · <b>English</b></p>

> **Stage 16: fixing virtual-screen activation and error messages after a reboot (3.2.2).** Addressing the user report of 2026-12-21 — "开机自动投屏 / 重试失败：驱动操作没有成功：Microsoft PnP 工具", "准备拓展屏失败: vdd: 设备节点存在，但屏幕未激活": the root cause is that 3.1.0 removed the PowerShell windows by changing `vdd.rs` to toggle / restart the driver's device node with plain `pnputil`, while on a node (`ROOT\DISPLAY\0001`, Problem 22) disabled across a reboot by 「退出时彻底关闭虚拟屏」 (`vdd_off_mode=deep`), an elevated `pnputil /enable-device` still returns exit code 1167 "device is not connected" (`Enable-PnpDevice -InstanceId 'ROOT\DISPLAY\0001' -Confirm:$false` recovered the node on the real device in 4.3 s); `pnputil`'s Chinese output is OEM-code-page (GBK) text decoded as UTF-8 (garbled), the GUI's `first_line()` kept only the first non-empty line (the "Microsoft PnP 工具" header) and `display.rs`'s `extend_inner` dropped the `ensure_on` error to report only "设备节点存在，但屏幕未激活". 3.2.2 makes `dx-display`'s `vdd.rs` fall back to a hidden (`CREATE_NO_WINDOW`) PowerShell `Enable-PnpDevice` / `Disable-PnpDevice -Confirm:$false` with status checks when `pnputil` fails and the failure is neither a cancelled UAC prompt (1223) nor "no node" (4) (toggle timeout 30 s, restart 40 s, 7 new unit tests), adds `decode_oem()` in `win32.rs` (`GetOEMCP` + `MultiByteToWideChar`), appends the driver error detail to the final error in `display.rs`, and makes `dx-app`'s `cli/gui.rs` use `message_summary()` to merge all non-empty lines; no settings change is needed. 3.2.2 (versionCode 82): final exe `dx-app-3.2.2.exe` 5,573,632 bytes (SHA256 `50723fe4…37649`), APK 157,987 bytes (versionCode 82); elevated extend-mode real-device probe 21/21 (2026-12-21 01:57:37–01:58:10, final exe `50723fe4…`), final gates 39 suites / 1473 passed / 0 failed / 4 ignored, full mirror e2e 163/163 (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; 2026-12-21 from 01:58:48, exe `50723fe4…` + APK vc82; minor1 scored 18/22 in the first pass because of the user's real boot-autostart scheduled task `\DroidExtend`, which an administrator backed up and temporarily removed, then 22/22 on rerun and the task was restored), 3.2.1 → 3.2.2 silent upgrade passed (20/20; Setup `/SILENT /NORESTART` upgraded `D:\DroidExtend` from 3.2.1 to 3.2.2 in about 3.2 s, registry DisplayVersion 3.2.2, install location `D:\DroidExtend` unchanged, no new directory, desktop shortcut argument `gui`, exe icon resource 1 group, and the installed 3.2.2 launched and exited cleanly), independent review conditional PASS (BLOCKER 0 / MAJOR 0 / MINOR 2 / OBS 8, see `docs/evidence/stage16/verifier-report.md`); see the [stage 16 acceptance report](../docs/STAGE16_FIX_CROSS_REBOOT_VDD_ENABLE_AND_ERRORS.en.md) (Chinese: ../docs/阶段16-修复跨重启后虚拟屏无法启用与错误信息.md) and the [v3.2.2 release page](https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.2) (released 2026-12-21 02:36:43 +08, release id 490295141, release commit `18782e7`, CI run 50664141996 success; release facts in acceptance report section 5.2; release notes `dist/notes-3.2.2.release.md`, hash in acceptance report section 5.2).

> **Stage 15: icons, tray activation and install-directory clarification (3.2.1).** Addressing three issues reported by the user on 2026-12-20: ① the window, taskbar, tray and exe file icons were missing — the `dx-app` exe carried no Win32 icon resource, the `tao` window never set `WM_SETICON` and the tray used `IDI_APPLICATION`; 3.2.1 adds `dx-shell/src/icon.rs` (embeds `DroidExtend.ico`, prefers `DroidExtend.ico` next to the exe, builds small / large icons per `SM_CXSMICON` / `SM_CXICON` with `CreateIconFromResourceEx`, sets them with `WM_SETICON` for the window and shares them with the tray, falling back to the generic icon on failure) and `dx-app/build.rs` (generates a `.res` from `DroidExtend.ico` at build time and links 7 `RT_ICON` + 1 `RT_GROUP_ICON` into the exe); ② the install directory is not hard-coded — the ISS keeps `DefaultDirName={localappdata}\Programs\{#AppName}` and `UsePreviousAppDir=yes`: a first install uses the default directory, an existing older version reuses the previous install location recorded in "Apps & features"; 3.2.1 shows a `cn.SelectDirReuse` / `en.SelectDirReuse` note on the first wizard page (without overriding a directory the user picks) drops `checkedonce` from the desktop-icon task and sets `[Setup] UsePreviousTasks=no` (so an old unticked state is not inherited), so an upgrade ticks it by default and refreshes the desktop shortcut (with the `gui` argument); ③ reopening from a shortcut after minimising to the tray failed — with the primary instance running elevated, a non-elevated second instance's cross-process `ShowWindow` was blocked by UIPI (`GetLastError=5`) and it exited silently; 3.2.1 adds a named auto-reset event `Local\DroidExtend.Activate` in `dx-shell/src/single.rs` (`OpenEventW EVENT_MODIFY_STATE` + `AllowSetForegroundWindow(ASFW_ANY)` + `SetEvent`): the second instance signals and exits 0 without triggering elevation / UAC, and the primary listens for the event and calls `show_window` (`SW_RESTORE` / `SW_SHOW` + `SetForegroundWindow`, logging `window shown from tray`). 3.2.1 (versionCode 81): final exe `dx-app-3.2.1.exe` 5,522,944 bytes (SHA256 `8789a59d…a3c407`), APK 157,987 bytes (versionCode 81), `DroidExtend.ico` 27,428 bytes; see the [stage 15 acceptance report](../docs/STAGE15_ICONS_TRAY_ACTIVATION_INSTALLER.en.md) (Chinese: ../docs/阶段15-图标托盘激活与安装目录修复.md) and the [v3.2.1 release page](https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.1) (published 2026-12-20; release record in acceptance report §5.2).

> **Stage 14: the five missing features are complete (3.2.0).** In the 3.0/3.1 Rust GUI five entry points returned `E_UNIMPLEMENTED` — `检查更新` (Check for updates), `下载并安装` (Download and install), `测一下数据线速度` (Measure the cable speed), `光标绘制检测` (Cursor drawing check) and `安装 USB 驱动` (Install the USB driver). 3.2.0 fills all five in and matches the old 2.4.9 Python host: `dx-update` went from scaffolding to a complete implementation (WinHTTP FFI, manual redirects + host allowlist, SHA-256/size/MZ/PE verification, atomic `.part` writes, 256 KB progress, cancellation, 200 MB cap, `update_dir`, `run_installer` writing `apply_update.ps1` for a hidden install and an automatic restart), `dx-shell` wires in the in-app update state machine and the automatic check, and `dx-app` gains the cable speed test, the cursor drawing check and USB driver installation. 3.2.0 was published on 2026-12-20 16:57 +08 (release 489853263, versionCode 80, `APP_DATE=2026-12-20`); see GitHub Releases and the [stage 14 acceptance report](../docs/STAGE14_IN_APP_UPDATE_LINKSPEED_CURSOR_USB_DRIVER.en.md).

> Related documents: [stage 16 acceptance report](../docs/STAGE16_FIX_CROSS_REBOOT_VDD_ENABLE_AND_ERRORS.en.md) (Chinese: [阶段16-修复跨重启后虚拟屏无法启用与错误信息.md](../docs/阶段16-修复跨重启后虚拟屏无法启用与错误信息.md)), [stage 15 acceptance report](../docs/STAGE15_ICONS_TRAY_ACTIVATION_INSTALLER.en.md) (Chinese: ../docs/阶段15-图标托盘激活与安装目录修复.md), [stage 14 acceptance report](../docs/STAGE14_IN_APP_UPDATE_LINKSPEED_CURSOR_USB_DRIVER.en.md) (Chinese: [阶段14-补齐五个缺失功能：程序内更新测速光标检测与USB驱动.md](../docs/阶段14-补齐五个缺失功能：程序内更新测速光标检测与USB驱动.md)), [stage 13 acceptance report](../docs/STAGE13_UAC_ELEVATION_WINDOWLESS_LOGS.en.md) (Chinese: [阶段13-UAC自提权去窗口与日志两档.md](../docs/阶段13-UAC自提权去窗口与日志两档.md)), [ADR.en.md](../docs/ADR.en.md) (Chinese: [ADR.md](../docs/ADR.md); stage 14 decision: ADR-016), [configuration compatibility freeze list](../docs/配置兼容冻结清单.md), [protocol freeze list](../docs/协议冻结清单.md) and the [Rust migration audit report](../docs/Rust迁移深度审计报告.md).

## Current status

- **Version**: `[workspace.package].version` in `rust/Cargo.toml` is the single version source (currently `3.2.2`, 2026-12-21, Android `versionCode 82`, `APP_DATE=2026-12-21`); `dx-core::VERSION` is compiled from it and `cargo xtask verify-version` checks every other version literal (`Cargo.lock`, contract tests, `AndroidManifest.xml`, the installer script, …).
- **Stage constant**: `STAGE = 7` / `STAGE_NAME = "gui-app-integration"` in `dx-core` is still the historical value (unchanged since stage 7); `dx-app --version` prints `DroidExtend 3.2.2 (stage 7: gui-app-integration)`, and so do the `stage` / `summary` lines of `cargo xtask version`.
- **Code status**: all 11 members are implemented, none is a placeholder: `dx-core`, `dx-protocol`, `dx-device`, `dx-session` (stages 1–3), `dx-display` (stage 4), `dx-media` (stage 5), `dx-input` (stage 6), `dx-shell` and the `dx-app` GUI (stage 7), `dx-update` (completed in stage 14; scaffolding before that), the `dx-app` streaming orchestration and the five entry points (stages 8–14) and `xtask` (owns the build/release since stage 9, the single entry point since stage 11).
- **Settings schema v1**: 48 known keys = the 44 frozen keys + `schema_version` (=1) + `theme` (default `auto`) + `auto_extra` (default `""`) + `log_verbose`; unknown keys are preserved; a file from a newer schema is read-only and never saved; a corrupt file is quarantined as `settings.json.corrupt-<unix_ms>`, and `.bak` can be restored or rejected; the previous valid file is backed up before saving; canonical JSON (UTF-8 without BOM, LF, 2-space indent, sorted keys, no trailing newline); in-process per-path lock + same-directory temp file fsync + atomic replace. Neither 3.2.0, 3.2.1 nor 3.2.2 changed the schema: `check_updates` / `check_prerelease` / `update_offered` are existing keys, so old settings load as-is.
- **Dependencies**: `dx-core` uses `serde = 1` (derive) and `serde_json = 1`; `dx-device` uses `miniz_oxide = 0.8.9` (`default-features = false`, `features = ["with-alloc"]`) for APK manifest DEFLATE; `dx-update` uses `sha2 = 0.11` and `url = 2.5` (WinHTTP is called through direct FFI — no `windows` / `reqwest` crate); `dx-shell` uses `serde_json = 1` plus `tao = 0.38` and `wry = 0.58` on Windows targets; `dx-protocol`, `dx-media`, `dx-display`, `dx-input`, `dx-session` and `dx-app` depend on workspace crates only; `xtask` uses `dx-core`, `miniz_oxide` and `serde_json`. No Tokio/crossbeam/parking_lot: everything is `std` threads, `sync_channel`, `Mutex`/`Condvar` and `TcpListener` (ADR-001). `Cargo.lock` is checked in and pins the dependency versions.
- **Toolchain**: `rust-toolchain.toml` pins `channel = "1.100.1"`, `profile = "minimal"`, `components = ["rustfmt", "clippy"]` (x86_64-pc-windows-msvc); `rust-version = "1.74"` is only the declared minimum. CI and local builds use the same pinned toolchain.
- **Verification status** (stage 16, 2026-12-21): final gates 39 suites / 1473 passed / 0 failed / 4 ignored (`cargo test --offline --workspace`; `DX_SYSTEM_LANG=en` also 39 / 1473 / 0 / 4); fmt / clippy / tests / verify-version / EN all green (`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --offline -- -D warnings`, `verify-version` checks 3.2.2 / versionCode 82 / 24 literals PASS); elevated extend-mode real-device probe **21/21** (2026-12-21 01:57:37–01:58:10, elevated through `admin_service`, final exe `50723fe4…`): `pnputil /disable-device` creates the disabled state (Problem 22) → `DroidExtend.exe --stream` re-enables the node automatically (log "虚拟屏已重新启用") → extend display `\\.\DISPLAY40` 1920x1080@60 at (-1920,0) → casting starts at +6.5 s, first frame at +10.0 s, stats at +18.5 s "采集 60 fps · 发送 10.0 Mbps · 手机 收 60 fps / 显示 60 fps · 16 ms", `display status` `{monitors:2, ours:1, state:ready, vdd_enabled:true, node problem 0 OK}`, audit of 134 samples: 0 visible console windows / 0 new shell child processes, WM_CLOSE exits 0 in 1.0 s ("收尾完成，退出。"), node back to Problem 22 on `deep` close; the cross-reboot 1167 scenario was verified separately on the real device (`pnputil` fails with 1167 + PowerShell `Enable-PnpDevice` succeeds; fallback and double-failure paths covered by unit / integration tests; within this boot `pnputil` succeeded directly, `fallback_used=False`); full mirror e2e 163/163 (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; 2026-12-21 from 01:58:48, exe `50723fe4…` + APK vc82; minor1 scored 18/22 in the first pass because of the user's real boot-autostart scheduled task `\DroidExtend`, which an administrator backed up and temporarily removed, then 22/22 on rerun and the task was restored); installer 3.2.1 → 3.2.2 silent-upgrade real-device check passed (20/20; Setup `/SILENT /NORESTART` upgraded `D:\DroidExtend` from 3.2.1 to 3.2.2 in about 3.2 s, registry DisplayVersion 3.2.2, install location `D:\DroidExtend` unchanged, no new directory, desktop shortcut argument `gui`, exe icon resource 1 group, and the installed 3.2.2 launched and exited cleanly); independent review conditional PASS (BLOCKER 0 / MAJOR 0 / MINOR 2 / OBS 8, see `docs/evidence/stage16/verifier-report.md`); final artifacts `dist/dx-app-3.2.2.exe` 5,573,632 bytes (SHA256 `50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649`), `dist/DroidExtend.apk` 157,987 bytes (SHA256 `4f679f7bb6b2f418d043636079bb4e5f244eaebb8cc7f451da2735fa2de26d99`, versionCode 82). The Stage 16 40-minute stability run was not repeated (the Stage 13 21-minute early-stopped record stands, with no PASS claim); Setup (`dist/DroidExtend-Setup-3.2.2.exe`, hash in acceptance report §4.2) and release facts are in the acceptance report (§5.2; released 2026-12-21 02:36:43 +08, release id 490295141, release commit `18782e7`, CI run 50664141996 success). Stage 15 final gates were 39 suites / 1465 passed / 0 failed / 4 ignored with full mirror e2e 163/163 (historical record kept); Stage 14 final gates were 39 suites / 1458 passed / 0 failed / 4 ignored with full mirror e2e 163/163 (historical record kept).
- **`Cargo.lock`**: not in `.gitignore` (the workspace contains binary crates) and committed with every version change.
- **Documentation language**: following the bilingual rule in `../AGENTS.md`, this directory keeps `README.md` (Chinese) and `README.en.md` (English) in pairs.

## Crate responsibilities

Members and responsibilities follow section 7.2 of the audit report (`../docs/Rust迁移深度审计报告.md`); the workspace dependency graph follows the DAG in section 7.3. Stages 1–16 have implemented every responsibility in the table below; the stage in parentheses is when it was completed.

| Member | Responsibility | Workspace dependencies |
| --- | --- | --- |
| `dx-core` | Settings schema, version and migration, paths and data directory, logging, clock, error types, version/i18n, notification types; keeps all 44 settings keys (**implemented in stage 1**) | none |
| `dx-protocol` | DXS3 video header, DXH1/DXP1/DXU1/DXL1/DXK1 payload formats, 9-byte touch records `<BHHI>`, clock-drift helper and test vectors (**implemented in stage 3**; covers the 438 frozen vectors, no injection or network) | `dx-core` |
| `dx-device` | ADB subprocess wrapper (timeout/cancel/kill), device discovery, orientation and physical size, reverse management, APK version/install/update confirmation, USB/HDC diagnostics; `AdbTransport` is injectable (**implemented in stage 2**) | `dx-core` |
| `dx-display` | Win32 display control (CCD/DEVMODE/modes/topology/DPI), virtual display driver status/install/uninstall/start-stop/mode XML/reload/restart, repair, self-heal, `--fix-display` backend; MttVDD ownership detection, 90-mode table cap, 2-second stop budget (**implemented in stage 4**; stage 16: `vdd.rs` falls back to a hidden-window PowerShell `Enable-PnpDevice` / `Disable-PnpDevice` when `pnputil` fails, OEM code-page decoding and error-detail appending) | `dx-core` |
| `dx-media` | `DroidCapture.exe` / `ffmpeg` subprocess management, arguments, Annex-B/length-prefixed reading, bounded queue ≤6 with backpressure, per-AU timestamps, IDR requests, crash restart/degrade, encoder probing and selection; `CaptureBackend` trait (**implemented in stage 5**) | `dx-core` |
| `dx-input` | Port 27184 listener, single active connection, 9-byte framing, MOVE folding, gesture/double-click state machine, `MouseInjector` trait + Win32 `SendInput`, DPI/physical desktop mapping, watchdog/stuck-key release, typed NOTICE (**implemented in stage 6**) | `dx-protocol`, `dx-core` |
| `dx-session` | State machine Idle/Starting/Streaming/Stopping, StreamServer (accept/handshake/single writer/uplink/timeout/backpressure), pump, `_keep_link`, capture watchdog, display/device orchestration, clock/recovery, cancellable (**session core in stage 3; real capture/display/stream orchestration since stage 8**) | `dx-protocol`, `dx-device`, `dx-display`, `dx-media`, `dx-input`, `dx-core` |
| `dx-update` | In-app updates (**complete since stage 14**): GitHub Releases queries (`latest` and the release list, pre-release ordering), asset selection (`DroidExtend-Setup-*.exe`), SHA-256/size/MZ/PE verification, `update_dir` policy, WinHTTP download (manual redirects + host allowlist, 200 MB cap, 256 KB progress, cancellation, atomic `.part` writes), `run_installer` writing `apply_update.ps1` (wait for the current PID to exit ≤180 s → silent `/SILENT /NORESTART /DIR=<install dir>` → restart the new exe → delete the installer/script → `apply_update.log`); proxy order environment variables > IE system proxy (`WinHttpGetIEProxyConfigForCurrentUser`, no PAC support) > direct. Code signing and an install result receipt remain future ADR-008 work | `dx-core`, `dx-device`; external `sha2`, `url` |
| `dx-shell` | Native window (tao/wry + WebView2), embedded frontend bridge, tray, single instance, native theme and close state machine, UAC self-elevation (stage 13), in-app update state machine `idle/downloading/installing/quitting/error` and the automatic check after start-up (stage 14), icon resource loading (`icon.rs`: window `WM_SETICON` + tray, embedded ICO / `DroidExtend.ico` next to the exe) and tray wake-up through the named event `Local\DroidExtend.Activate` (stage 15) | `dx-core`, `dx-session`, `dx-update`; external `serde_json` and `tao`/`wry` on Windows targets |
| `dx-app` | Entry point and argument parsing, start-up order, composition root, `HostBackend`, `device`/`proto`/`session`/`display`/`media`/`input`/`gui` subcommands, `--fix-display`, logging/panic fallback; stage 14 adds the cable speed test (`adb reverse tcp:27199` + `toybox nc` on the phone), the cursor drawing check (15 system cursors → `diagnostics\cursor-report-YYYYMMDD-HHMMSS.zip`) and USB driver installation (bundled inf or the official download URL); stage 15 adds `build.rs`, which generates a `.res` from `DroidExtend.ico` at build time and links it into the exe (7 `RT_ICON` + 1 `RT_GROUP_ICON`); stage 16 `cli/gui.rs` merges all non-empty lines with `message_summary()`, so the UI and log show the full driver failure reason | every other runtime crate |
| `xtask` | Workspace automation: `version`, `check`, `verify-version`, `hash`, `build-info`, `build` (apk/exe/installer/all), `set-version`, `bump`, `release`, `auto-release`; the single entry point for build/release/version since stage 11 | `dx-core`, `miniz_oxide`, `serde_json` |

Dependency direction: `dx-app -> dx-shell -> dx-session -> {dx-protocol, dx-media, dx-device, dx-display, dx-input} -> dx-core`, plus `dx-shell -> {dx-update, dx-core}`, `dx-update -> {dx-device, dx-core}`, `dx-input -> dx-protocol` and `xtask -> dx-core`; there are no cycles. `dx-display` does not depend on `dx-session`, `dx-media` does not depend on `dx-display`, and `dx-input` does not depend on `dx-media`. `xtask` links no runtime UI/capture crate.

Risk notes (rules any implementation must keep): `dx-shell` owns the WebView2 COM objects and the embedded frontend bridge; the `dx-update` verification and install path must keep the rule "if any single check fails, do not install"; the `dx-app` single-instance check must run before any heavy initialisation.

## Commands

All commands below run either from the repository root or inside `rust/` (Windows PowerShell examples):

```powershell
cd rust
<# 1) workspace version, stage, stage summary and member list #>
cargo xtask version
cargo run -p xtask -- version     # same as above, without relying on the alias

<# 2) run all tests and print a per-suite summary (runs cargo test --workspace --offline --no-fail-fast) #>
cargo xtask check

<# 3) verify that every version literal matches Cargo.toml #>
cargo xtask verify-version

<# 4) build artifacts into dist/ (APK / exe / Inno installer / all; add --dry-run to plan only) #>
cargo xtask build apk
cargo xtask build exe
cargo xtask build installer
cargo xtask build all

<# 5) version and release (bump only increments versionCode when the version string changes) #>
cargo xtask bump patch                 # or minor | major
cargo xtask set-version 3.2.2
cargo xtask release 3.2.2 --notes dist\notes-3.2.2.release.md
cargo xtask auto-release 3.2.3 --notes dist\notes-3.2.3.release.md   # beta prerelease

<# 6) run the tests directly (without xtask) #>
cargo test --workspace --all-targets --offline

<# 7) run dx-app #>
cargo run -p dx-app -- --version
cargo run -p dx-app -- --help
cargo run -p dx-app -- gui
cargo run -p dx-app -- display help
cargo run -p dx-app -- media help
cargo run -p dx-app -- input help

<# 8) xtask help #>
cargo xtask help

<# the same checks CI (.github/workflows/rust.yml) runs #>
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
```

The `cargo xtask` alias lives in `.cargo/config.toml` (`[alias] xtask = "run --package xtask --"`) and only applies inside `rust/` and its subdirectories; from the repository root use `cargo run --manifest-path rust\Cargo.toml -p xtask -- <cmd>`.

### `dx-app` subcommands

`dx-app` is the host entry point; `gui` opens the native DroidExtend window (since stage 7), while the other subcommands open no window and exist for verification and troubleshooting. With `--json` stdout carries JSON only; exit codes are `0` success, `1` runtime error, `2` usage error. Common forms:

```powershell
dx-app.exe --version                                  # DroidExtend 3.2.2 (stage 7: gui-app-integration)
dx-app.exe --help
dx-app.exe gui [--minimized] [--stream] [--data-dir DIR] [--config FILE]
dx-app.exe --fix-display [--no-box] [--json]          # lightweight display topology repair, does not load WebView2
dx-app.exe device devices --json                      # ADB / devices / APK / reverse
dx-app.exe device prepare --serial d1de99c4 --no-reinstall --answer-update yes
dx-app.exe proto header --width 1920 --height 1080 --fps 60 --note "NVENC VBR Q20 · 40Mbps" --stamp 1000000
dx-app.exe session run --replay tests/fixtures/stage3/replay-320x180-2s.h264 --fps 60 --duration 8 --json --no-log
dx-app.exe display status --json                      # status/scan/extend/mirror/retarget/attach/detach/stop/topology/release/vdd/xml/self-heal/power-off
dx-app.exe media list --json                          # list / capture (native|ddagrab|gdigrab)
dx-app.exe input help                                 # serve / map / desktop / auth-vector
```

- Global options: `--version`/`-V`, `--help`/`-h`, `--json`, `--data-dir DIR`, `--config PATH`, `--legacy-settings PATH`, `--migrate-legacy`, `--migrate-old-data`, `--no-migrate`, `--save`, `--log PATH`, `--no-log`.
- `gui` drives the embedded frontend through `HostBackend`: snapshots, logs, form settings, session/device/display orchestration, terms acceptance, reset and shutdown clean-up; since stage 14 it also covers the five entry points `检查更新` (Check for updates), `下载并安装` (Download and install), `测一下数据线速度` (Measure the cable speed), `光标绘制检测` (Cursor drawing check) and `安装 USB 驱动` (Install the USB driver). Since stage 16, when a driver operation fails the UI and log show the full reason (`message_summary()` merges all non-empty lines instead of only the first line).
- In a sandboxed session such as DSH an exe inside the workspace cannot write outside it (`os error 5`); for real-world scenarios copy the release `dx-app.exe` outside the workspace (for example `D:/probe_test/`) and run it there.

### `xtask version`

Reads `[workspace.package].version` from `Cargo.toml` and compares it with the `VERSION` compiled into `dx-core`; a mismatch is an error with exit code 2 (re-running the command triggers a rebuild). Sample output (`cargo` 1.100.1; `stage` / `summary` are the historical stage-7 values, `version` is the current workspace version):

```text
DroidExtend workspace
  version : 3.2.2
  stage   : 7 (gui-app-integration)
  summary : Stage 7: GUI and application integration; dx-shell hosts the native tao/wry window with a webview bridge, tray, single-instance guard, native theme and close state machine, while dx-app implements the headless-testable HostBackend (snapshot, logs, form settings, session/device/display orchestration, terms, reset and shutdown clean-up) for the embedded web UI.
  members : 11 (dx-core, dx-protocol, dx-media, dx-display, dx-device, dx-input, dx-session, dx-update, dx-shell, dx-app, xtask)
```

### `xtask check`

- Runs `cargo test --workspace --offline --no-fail-fast`: offline, and a failure does not stop the remaining test targets.
- Echoes cargo's stdout/stderr unchanged first, then prints a per-suite table (columns `suite` / `result` / `passed` / `failed` / `ignored`) with a `TOTAL` row, and a final `Result: PASS` or `Result: FAILED` line with details.
- Suite names come from the `Running unittests <path> (target/debug/deps/<target>-<hash>.exe)` and `Doc-tests <crate>` lines on stderr (path separators are normalised to `/` on Windows); results come from `test result: ok/FAILED. N passed; M failed; K ignored; ...` on stdout. A suite line without a matching result is marked `NO RESULT` and fails the run.
- Exit codes: `0` = everything passed and cargo exited 0; when cargo itself fails its exit code is propagated (tests failing usually give `101`); `2` = usage error, missing `Cargo.toml` or cargo could not be started; `1` = cargo exited 0 but a suite has no result.
- The `cargo test` child gets `TMP`/`TEMP` pointed at `target/xtask-tmp` inside the workspace (created automatically under the ignored `target/`), so rustdoc's doc-test temp directory does not depend on the user's shared temp directory.
- Known limitation: the summary pairs suite lines with result lines in order; under `--no-fail-fast`, a test target that fails to compile and never prints a `Running` line does not appear in the table — only cargo's raw output and the exit code show the failure.

### Test and lint conventions

- Workspace-wide lints (`[workspace.lints]`): `unsafe_code = "deny"`, `unused_must_use = "deny"`, `missing_docs = "warn"`, `rust_2018_idioms = "warn"`, `unreachable_pub = "warn"` and `clippy::all = "warn"`; every member inherits them through `[lints] workspace = true`.
- Every crate currently has `publish = false`.
- Test composition (stage 16: the stage 15 final gates were 39 suites / 1465 passed / 0 failed / 4 ignored and the stage 14 baseline was 39 test suites / 1458 passed / 0 failed / 4 ignored; stage 16 adds 8 tests (including 7 `vdd.rs` unit tests: `pnputil` failure falls back to PowerShell, double failure, UAC cancel / no-node no-retry and OEM decoding), and the final gates are 39 suites / 1473 passed / 0 failed / 4 ignored; see the acceptance report §4.1 for the full suite and pass counts): unit tests in each crate, the stage 1–16 public API contract tests, the frozen protocol vectors, the session replay and fake-phone matrix, the GUI probes (`probe_ui_actions`, `probe_linkspeed`) and the unit and integration tests for update verification, download and the install script; contract tests such as `members_match_root_manifest` and `manifest_version_matches_dx_core` check that `rust/Cargo.toml` and the member list and version in `xtask` agree.
- `dist/DroidExtend.apk` is the oracle for two `dx-device` contract tests: when the file exists they assert its versionCode/versionName, so after a version bump run `cargo xtask build apk` before `cargo test`, or they fail against the stale APK.
- In a restricted sandbox session a local `cargo test` needs `TEMP`/`TMP` pointed inside the workspace (for example `rust/target/test-tmp`); `cargo xtask check` already does this.

## Relation to the release flow / CI

- **`xtask` is the single build/version/release entry point** (since stage 11): the Python build and release scripts are gone; `cargo xtask release` handles commit + tag + push + GitHub Release + asset upload + checksum table + API verification; a beta prerelease body must start with three lines `⚠️极度不建议更新该beta版` (added automatically by `release` / `auto-release`; do not put them in the notes file); `cargo xtask auto-release` orchestrates bump → fmt/clippy → `build apk` + `build exe` + `build installer` → `cargo test` → `xtask check` → artifact verification → `release --prerelease` → API verification.
- **The 3.2.2 release command** (run from the repository root): `cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- release 3.2.2 --notes dist\notes-3.2.2.release.md --asset dist\dx-app-3.2.2.exe --asset dist\Stage16-AcceptanceReport-zh.md --asset dist\Stage16-AcceptanceReport-en.md --asset dist\Stage16-Evidence-and-Release.zip --branch rust-rewrite` (`DroidExtend.apk` and `DroidExtend-Setup-3.2.2.exe` are default assets and need no `--asset`). Build and inspect the artifacts by hand first — `release` never rebuilds anything. 3.2.1 is published (2026-12-20) and 3.2.0 is already published (release 489853263, 2026-12-20 16:57 +08).
- **Rust CI**: `.github/workflows/rust.yml` runs on `push`/`pull_request` when `rust/**` or the workflow itself changes (`windows-latest`), with `dtolnay/rust-toolchain@master` + `toolchain: 1.100.1` + `rustfmt, clippy`, and runs `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --all-targets` (without `--offline`; a clean runner needs the network for dependencies), a `dx-app --version/--help` smoke test, and `cargo run -p xtask -- version/check`.

## Stage 16 documents and evidence

- **Stage 16 (3.2.2)**: acceptance report [STAGE16_FIX_CROSS_REBOOT_VDD_ENABLE_AND_ERRORS.en.md](../docs/STAGE16_FIX_CROSS_REBOOT_VDD_ENABLE_AND_ERRORS.en.md) | [阶段16-修复跨重启后虚拟屏无法启用与错误信息.md](../docs/阶段16-修复跨重启后虚拟屏无法启用与错误信息.md) (Chinese); evidence folder `../docs/evidence/stage16/` (elevated extend-mode real-device probe 21/21, gates and hashes 39 suites / 1473 passed / 0 failed / 4 ignored; fmt / clippy / tests / verify-version / EN all green); decision ADR-018; release notes `../dist/notes-3.2.2.release.md`; evidence and release bundle `../dist/Stage16-Evidence-and-Release.zip`.
- **Stage 15 (3.2.1)**: acceptance report ../docs/STAGE15_ICONS_TRAY_ACTIVATION_INSTALLER.en.md | ../docs/阶段15-图标托盘激活与安装目录修复.md (Chinese); evidence folder `../docs/evidence/stage15/` (icon extraction and probes, non-elevated / elevated activation probes, tray overflow re-check, real-device installer upgrade, gates and hashes 39 suites / 1465 passed / 0 failed / 4 ignored; fmt / clippy / tests / verify-version / EN all green); release notes `../dist/notes-3.2.1.release.md`; evidence and release bundle `../dist/Stage15-Evidence-and-Release.zip`.
- **Stage 14 (3.2.0)**: acceptance report [STAGE14_IN_APP_UPDATE_LINKSPEED_CURSOR_USB_DRIVER.en.md](../docs/STAGE14_IN_APP_UPDATE_LINKSPEED_CURSOR_USB_DRIVER.en.md) | [阶段14-补齐五个缺失功能：程序内更新测速光标检测与USB驱动.md](../docs/阶段14-补齐五个缺失功能：程序内更新测速光标检测与USB驱动.md) (Chinese); evidence folder `../docs/evidence/stage14/` (GUI probes `probe_ui_actions_final` 19/19, `probe_linkspeed_final` 8/8, gates, builds and hashes); decision ADR-016; release notes `../dist/notes-3.2.0.release.md`; evidence and release bundle `../dist/Stage14-Evidence-and-Release.zip`.
- **Stage 13 (3.1.0)**: acceptance report [STAGE13_UAC_ELEVATION_WINDOWLESS_LOGS.en.md](../docs/STAGE13_UAC_ELEVATION_WINDOWLESS_LOGS.en.md) | [阶段13-UAC自提权去窗口与日志两档.md](../docs/阶段13-UAC自提权去窗口与日志两档.md) (Chinese); evidence folder `../docs/evidence/stage13/`.
- **Stages 0–12**: acceptance reports (Chinese/English pairs) and evidence folders live under `../docs/` and `../docs/evidence/`; this directory references them instead of copying content, and the [root README](../README.en.md) stage history is the index.

## Licence

Like the rest of the repository, MITNC-1.0 (MIT + NO CLAUDE) (see `../LICENSE`; source-available, not OSI-approved open source, with Anthropic, PBC and its affiliates excluded from the grant).
