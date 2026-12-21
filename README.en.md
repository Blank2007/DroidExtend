<p align="center">
  <a href="assets/intro-en.svg"><img src="assets/intro-en@2x.png" alt="DroidExtend — turn your Android phone into a real second display for Windows over a single USB cable" width="100%"></a>
</p>

<p align="center">
  <a href="README.md">简体中文</a> · <b>English</b>
</p>

<p align="center">
  <a href="https://github.com/Blank2007/DroidExtend/actions/workflows/ci.yml"><img src="https://github.com/Blank2007/DroidExtend/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MITNC--1.0-red.svg" alt="License: MITNC-1.0"></a>
  <img src="https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011-0078D6.svg" alt="Platform: Windows 10 / 11">
  <img src="https://img.shields.io/badge/Platform-Android%205.0%2B-3DDC84.svg" alt="Platform: Android 5.0+">
  <a href="https://github.com/Blank2007/DroidExtend/releases/latest"><img src="https://img.shields.io/github/v/release/Blank2007/DroidExtend" alt="latest release"></a>
</p>

# DroidExtend — turn your Android phone into a Windows extended display over a USB cable

One USB cable, and your phone instantly becomes a second monitor for your PC: **not screen mirroring — a real extension of the desktop.**
You can drag windows off your laptop screen onto the phone and drive them with the mouse right there.

* Resolution, refresh rate, frame rate, bitrate and quality are **all configurable**
* Runs over the USB cable (adb) — **no Wi-Fi, no shared subnet, no third-party app to install**
* Host side: a native Rust program (the `dx-app` / `dx-shell` crates under `rust/`; the default host since 3.0.0 — no Python needed; since 3.0.1 building and releasing also live in Rust `xtask`, and the repository contains no Python development tools any more; 3.0.2 fixes the "you must enter a full path with a drive letter" error when 2.4.9's old in-app updater runs the installer; since 3.1.0 the program requests administrator rights only once at startup and never again for the rest of the session, no PowerShell / cmd console window appears in the background, and the log is compact like 2.x by default with a "完整日志" (verbose log) option in Settings; 3.2.0 completes the five missing GUI entry points — in-app updates (Check for updates / Download and install), the cable speed test, cursor check and USB driver install — matching the 2.4.9 behaviour; 3.2.1 fixes the window / taskbar / tray / exe file icon (embedded ICO + runtime loading), reopening from a shortcut after minimising to the tray (a named event wakes the primary instance, no UAC), and reuses the previous install location recorded in "Apps & features" while refreshing the desktop shortcut) plus the bundled native capturer (desktop duplication -> NVENC hardware encoding, no ffmpeg involved), falling back to ffmpeg ddagrab on a machine without an NVIDIA card; 3.2.2 fixes automatic casting / virtual-screen activation failing after a reboot when 「退出时彻底关闭虚拟屏」 (shut the virtual screen down for real) is selected: 3.1.0–3.2.1 switched the driver device-node toggle / restart to plain `pnputil`, which returns exit code 1167 on a node disabled across a reboot; 3.2.2 falls back to a hidden-window PowerShell `Enable-PnpDevice` / `Disable-PnpDevice` when `pnputil` fails, decodes driver output with the OEM code page and shows the complete driver error — no settings change needed; 3.3.0 brings back the four live metrics on the main window (capture fps / send Mbps / phone fps / display ms) and the capture-GPU readout (which now follows the selected capture card), adds a 「采集显卡」 (capture GPU) dropdown under ≡ → Settings → Device to pick the capture card (AMD integrated GPU + AMF encoding also captures through ddagrab now instead of falling back to gdigrab), stops keeping the `tcp:27184` tunnel while touch control is off (tapping the phone picture no longer freezes the stream for about a second), adds a phone-side 「断开连接或停止投屏后 5 秒自动退出」 switch (exit 5 seconds after the link drops or streaming stops, on by default), and explains why the NVIDIA Control Panel cannot see the virtual display
* Phone side: the bundled `dist/DroidExtend.apk`

---

> ### 🤖 The code in this repo was written by AI
>
> **Every line of source was written by an AI coding agent** — inside **DeepSeek Harness**, using the
> **deepseek-flash** model, written from scratch in a handful of sessions between 2026-10-10 and
> 2026-10-16; every release since
> has been maintained by it in this same repository.
> The human ([@Blank2007](https://github.com/Blank2007)) supplies the requirements, plugs in a real device, clicks
> "Yes" when admin rights are needed, and signs off on the result.
>
> The whole story — including every pitfall we hit and all the measured numbers — is in
> **[CHANGELOG.en.md](CHANGELOG.en.md)** (English; the Chinese original is **[开发日志.md](开发日志.md)**).
> Two of the bugs in there are, I think, worth a read:
> **a 100 ms delay caused by a single `p.stdout.read()`**, and **a display-configuration problem that only
> reproduced if you changed directories and turned out to be the AI session sandbox blocking it**.

**What makes it different**

| | |
|---|---|
| 🖥️ **A real extended desktop** | Not mirroring. A new display shows up under `Win+P`, windows can be dragged onto it, and the mouse can click right on it |
| 🔌 **Pure USB** | Runs over an `adb reverse` tunnel: no Wi-Fi, no shared subnet, no third-party app on the phone |
| ⚡ **Low latency** | **15 ms to the glass** (the 2.0.0 definition: the host put it on the wire -> it is really on the screen; 2.1.1 measured p50 15 ms / p90 18-20 ms, of which 0-2 ms transfer and 11-18 ms decode plus present, and it stays there for the whole session) |
| 👆 **Reverse control** | Taps / drags / a half-second hold = right click / two-finger scrolling on the phone are injected straight into Windows |
| 🧹 **Stop and it is gone** | Hit `停止` (Stop), or quit the program, and the virtual display is removed from the system immediately — no ghost monitor left behind. Pulling the cable without stopping leaves the screen in place for now; stop once after reconnecting and it goes |
| 🎛️ **Fully hardware-accelerated pipeline** | Native capture (zero-copy desktop duplication) → `h264_nvenc` (GPU encoding) → `MediaCodec` (phone hardware decoding); capture and encoding barely touch the CPU. Without an NVIDIA card it falls back to ffmpeg `ddagrab` automatically |
| 📦 **Works out of the box** | An installer of about 28 MB (since 3.0.0 without the Python runtime and `_internal\`) with ffmpeg / adb / the driver / the APK all inside — nothing else to prepare after installing |
| 🔄 **Verified update packages** | Since 3.2.0 in-app updates work: "Check for updates" on the About page queries GitHub Releases (tick 「测试版也算上」 (include pre-releases) to see prereleases too), offers a dialog with the release notes and "Open download page" / "Download and install"; the package must pass verification (size / SHA256 / file format — **if verification fails, it doesn't install**) and then installs silently and restarts, with no window. About 3 seconds after start-up the program also checks automatically when enabled (default on, after the terms are accepted), shows a tray notification and — while not streaming — one dialog per version. Versions before 3.2.0 (including 3.0.2 / 3.1.0) have no updater and need one manual install of a current installer |
| 🪟 **Icons and tray wake-up** | Since 3.2.1 the program carries its own `DroidExtend` icon resources: the window title bar, taskbar, tray, tray overflow popup and the exe file itself all show the **D** icon (the `DroidExtend.ico` next to the exe is preferred when present, otherwise the embedded copy is used). After minimising to the tray, clicking the Start menu / desktop shortcut wakes the existing window through the named event `Local\\DroidExtend.Activate` (even when the primary instance runs as administrator — no UAC prompt, and no longer silently failing because UIPI blocked it); an upgrade ticks the desktop-shortcut task by default and refreshes the shortcut with the `gui` argument |
| 🖥️ **Virtual-screen recovery across reboots** | 3.2.2 fixes automatic casting / activation failing after a reboot when 「退出时彻底关闭虚拟屏」 (the default) is selected: 3.1.0–3.2.1 replaced the PowerShell toggle of the driver's device node with plain `pnputil`, and on a node disabled across a reboot (Problem 22) `pnputil /enable-device` returns exit code 1167 "device is not connected"; 3.2.2 falls back to a hidden (`CREATE_NO_WINDOW`) PowerShell `Enable-PnpDevice` / `Disable-PnpDevice -Confirm:$false` when `pnputil` fails (unless the user cancelled UAC) and checks the status, decodes `pnputil` output with the OEM code page, and reports the full driver failure reason in the log and UI (no longer just the garbled "Microsoft PnP 工具" header line or the generic "设备节点存在，但屏幕未激活"); no settings change needed |
| 🎛️ **Live metrics and capture GPU** | Since 3.3.0 the four live metrics on the status line (capture fps / send Mbps / phone fps / display ms) and the capture-GPU entry on the grey detail line are shown again (3.2.x left them at `-` / blank because they were never wired up); ≡ → Settings → Device has a new 「采集显卡」 (capture GPU) dropdown (Auto (recommended) or a specific card) that takes effect on the next stream start; turning off 「手机触摸控制电脑」 (phone touch controls the PC) also removes the touch `tcp:27184` tunnel, so tapping the phone picture no longer stalls video for about a second; AMD integrated GPU + AMF encoding (`h264_amf` / `hevc_amf`) also captures through ddagrab (same-GPU and cross-GPU device binding, no fallback to gdigrab); the capture-GPU readout follows the selected card; the phone's display settings gain an 「Exit 5 seconds after the link drops or streaming stops」 switch (on by default, never triggers if the phone never connected) |

> **Just want the ready-made binaries?**
> * Installer ⬇️ **[the latest release](https://github.com/Blank2007/DroidExtend/releases/latest)** (named like `DroidExtend-Setup-3.3.0.exe`, about 28 MB)
> * Phone app ⬇️ **[DroidExtend.apk](https://github.com/Blank2007/DroidExtend/releases/latest/download/DroidExtend.apk)** (about 160 KB)
> * Prefer the old version or need to roll back: the 2.4.9 installer (Python + pywebview host, the fallback stable release, `DroidExtend-Setup-2.4.9.exe`, about 41 MB) stays available at [v2.4.9](https://github.com/Blank2007/DroidExtend/releases/tag/v2.4.9)
>
> You can also grab them from the [Releases](https://github.com/Blank2007/DroidExtend/releases) page.
> Note that the installer's **filename carries the version number**, so the link above points at the releases page
> rather than a direct download. This repository holds source only — the binary dependencies (ffmpeg, adb, the
> Android SDK, the virtual display driver) add up to about 350 MB and are not checked in.

## What changed in each release

That lives in **[CHANGELOG.en.md](CHANGELOG.en.md)** (English) and its Chinese original
**[开发日志.md](开发日志.md)** — one section per version, with the measurements taken at the
time and the pitfalls hit along the way.
This document only covers how to use it.

The Rust rewrite proceeds in stages. The Stage 0 (baseline and admission freeze) acceptance report is [STAGE0_ACCEPTANCE.en.md](docs/STAGE0_ACCEPTANCE.en.md); its cloud backup is published as [v3.0.0-beta.1](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.1) (prerelease, behavior identical to 2.4.9, no Rust replacement yet). Stage 1 (Rust workspace and application skeleton) was accepted on 2026-12-15; its report is [STAGE1_WORKSPACE_SKELETON.en.md](docs/STAGE1_WORKSPACE_SKELETON.en.md), and its cloud backup is published as [v3.0.0-beta.2](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.2) (prerelease, behavior identical to 2.4.9, no Stage 2 implementation). Stage 2 (ADB and Android device management) was accepted on 2026-12-16; its report is [STAGE2_ADB_ANDROID_DEVICE_MANAGEMENT.en.md](docs/STAGE2_ADB_ANDROID_DEVICE_MANAGEMENT.en.md), and its cloud backup is published as [v3.0.0-beta.3](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.3) (prerelease, behavior identical to 2.4.9, no later-stage implementation). Beta prereleases after each accepted stage are automated by `tools/auto_release.py` (since Stage 11 `cargo xtask auto-release`; the old script has been removed) with the release body starting with three beta warning lines; the stable release is 2.4.9 (the Rust GUI host since 3.0.0). Stage 3 (protocol and session management) has been implemented and verified on the real device, and per the user's instruction was auto-published on 2026-12-17 as prerelease [v3.0.0-beta.4](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.4) (behavior identical to 2.4.9, no later-stage implementation, awaiting acceptance; `Rust CI` run `49840877062` success); its report is [STAGE3_PROTOCOL_AND_SESSION.en.md](docs/STAGE3_PROTOCOL_AND_SESSION.en.md). Stage 4 (display control: `dx-display` and the `display` CLI) has been implemented and verified by an independent verifier and on the real machine (2026-12-18), and per the user's instruction was auto-published as prerelease [v3.0.0-beta.5](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.5) (behavior identical to 2.4.9, no later-stage implementation, awaiting acceptance); its report is [STAGE4_DISPLAY_CONTROL.en.md](docs/STAGE4_DISPLAY_CONTROL.en.md) (Chinese: [阶段4-显示控制.md](docs/阶段4-显示控制.md)). Stage 5 (capture and media orchestration: `dx-media`, the `dx-session` measurement chain and the `media` / `session --capture` CLI) has been implemented and verified by an independent verifier and on the real machine (2026-12-18), and per the user's instruction was auto-published as prerelease [v3.0.0-beta.6](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.6) (behavior identical to 2.4.9, no later-stage implementation, awaiting acceptance; `Rust CI` run `50326151361` success); its report is [STAGE5_MEDIA_CAPTURE.en.md](docs/STAGE5_MEDIA_CAPTURE.en.md) (Chinese: [阶段5-采集与媒体编排.md](docs/阶段5-采集与媒体编排.md)). Stage 6 (input and touch port: `dx-input`, the `dx-session` touch integration and the `input` / `session --touch` CLI) has been implemented and verified by an independent verifier and on the real machine (2026-12-19), and per the user's instruction is auto-published by `tools/auto_release.py` as prerelease [v3.0.0-beta.7](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.7) (behavior identical to 2.4.9, no later-stage implementation, awaiting acceptance; publication facts are in section 5.3 of the acceptance report and section 67 of [CHANGELOG.en.md](CHANGELOG.en.md)); its report is [STAGE6_INPUT_AND_TOUCH.en.md](docs/STAGE6_INPUT_AND_TOUCH.en.md) (Chinese: [阶段6-输入与触摸.md](docs/阶段6-输入与触摸.md)). Stage 7 (GUI and application integration: the Rust native window `dx-shell` and the opt-in `dx-app gui` host) has been implemented and verified in real windows and on the real device (2026-12-19), and per the user's instruction is auto-published by `tools/auto_release.py` as prerelease [v3.0.0-beta.8](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.8) (the default host is still the old pywebview `DroidExtend.exe`, behaviour identical to 2.4.9, no later-stage implementation, awaiting acceptance; publication facts are in the acceptance report and section 69 of [CHANGELOG.en.md](CHANGELOG.en.md)); its report is [STAGE7_GUI_APP_INTEGRATION.en.md](docs/STAGE7_GUI_APP_INTEGRATION.en.md) (Chinese: [阶段7-GUI与应用集成.md](docs/阶段7-GUI与应用集成.md)). Stage 8 (Android client adaptation: touch auth handshake and scroll normalisation) has been implemented and verified on the real-device matrix (2026-12-19); its report is [STAGE8_ANDROID_CLIENT_AUTH.en.md](docs/STAGE8_ANDROID_CLIENT_AUTH.en.md) (Chinese: [阶段8-Android客户端适配.md](docs/阶段8-Android客户端适配.md)). The Android client changes are live in the APK built for prerelease [v3.0.0-beta.9](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.9) (auto-published 2026-12-19; publication facts are in acceptance report §7.3 and section 71 of [CHANGELOG.en.md](CHANGELOG.en.md)). Stage 9 (build and upgrade chain) has been implemented, verified locally and independently re-verified (2026-12-19; verifier PASS within the local verifiable boundary): `xtask` adds `verify-version`/`hash`/`build-info`/`build`/`release --dry-run` subcommands (build/release dry-runs have no side effects), the installer keeps user data on uninstall by default and cleans autostart (`/DELETEUSERDATA` deletes data and never deletes the token), `android/build.py` adds a keystore guard, `tools/toolchain.lock.json` pins the toolchain versions, and `rust.yml` adds version/hash checks and the Python packaging test step; the acceptance reports are [STAGE9_BUILD_AND_UPGRADE.en.md](docs/STAGE9_BUILD_AND_UPGRADE.en.md) (Chinese: [阶段9-构建与升级链.md](docs/阶段9-构建与升级链.md)) and the evidence is `docs/evidence/stage9/`; the [v3.0.0-beta.10](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.10) prerelease was auto-published on 2026-12-19 (release commit `7d2bd03`, prerelease, `latest` is still v2.4.9; publication facts are in section 73.3 of [CHANGELOG.en.md](CHANGELOG.en.md) and acceptance report §8.3; real builds, UAC install/upgrade/uninstall, CI runner and `dx-update` end-to-end remain unverified); old 2.4.9 was the default host and latest stable release before 3.0.0 (upgrade and rollback paths below). Stage 10 (default host switch and Python runtime removal) has been implemented and released with the stable 3.0.0 on 2026-12-19: the installed `DroidExtend.exe` is now the Rust GUI host (renamed from `dx-app-3.0.0.exe`, started with the `gui` subcommand explicitly or implicitly), the Python runtime, the old pywebview host and the PyInstaller pipeline are removed, and the front-end assets moved to `rust/dx-shell/web`; acceptance reports are [STAGE10_3_0_0_RELEASE.en.md](docs/STAGE10_3_0_0_RELEASE.en.md) (Chinese: [阶段10-3.0.0正式版与Python移除.md](docs/阶段10-3.0.0正式版与Python移除.md)), and verification / release facts are in section 75 of [CHANGELOG.en.md](CHANGELOG.en.md) and on the [v3.0.0 release page](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0) (a stable release, release id `488608897`, `prerelease=false`; `latest` now points to `v3.0.0`; release commit `68d2fa0`; the sizes/SHA-256 of the 6 assets are on the release page and in section 75.3 of the changelog); 2.4.9 (Python host) keeps its installer, branch and tag and can be reinstalled at any time. Stage 11 (build / release / test tooling moved into `xtask`, all Python development tools removed, autostart ownership MINOR-1 fixed, plus two user-visible defects found by full real-device testing fixed: mirror mode outputs the mirrored display's native resolution in full and settings-page checkboxes stay in sync) has been implemented, verified locally and tested fully on the real device (2026-12-19); stable [v3.0.1](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.1) was released on 2026-12-19 17:52:04 +08 (release id `488964569`, `prerelease=false`, `draft=false`; `latest` now points to `v3.0.1`; release commit `0278e50`, annotated tag `v3.0.1`; sizes/SHA-256 of the 6 assets and the auto-appended 「### 校验」 table are on the release page and in section 77.3 of [CHANGELOG.en.md](CHANGELOG.en.md)); `Rust CI` failed on release commit `0278e50` for one `xtask` CRLF version-rewrite test, and the fix-forward commit `a7e9d90` made CI run `50474774336` succeed (tag and artifacts unchanged; post-fix local gates 31 suites / 1368 passed); the independent verifier verdict is `PASS` (local verifiable scope, with boundaries; BLOCKER 0 / MAJOR 0, MINOR-1..6 and GAP-1/3/4, UNVERIFIED-2 closed, GAP-2/5 and UNVERIFIED-3 still open); the acceptance report is [STAGE11_NATIVE_TOOLCHAIN_AND_3_0_1.en.md](docs/STAGE11_NATIVE_TOOLCHAIN_AND_3_0_1.en.md) (Chinese: [阶段11-构建发版迁移与3.0.1.md](docs/阶段11-构建发版迁移与3.0.1.md)), with evidence under `docs/evidence/stage11/`. Stage 12 (the 3.0.2 hotfix) fixes the failure of 2.4.9's in-app update: the old 2.4.9 updater passes `/DIR=D:\` to the installer, Inno Setup rejects a drive root and reports "you must enter a full path with a drive letter" (「您必须输入一个带驱动器盘符的完整路径」), and the installer exits with code 1; the 3.0.2 installer detects an unusable `/DIR` value in `InitializeWizard` and falls back to the previous install path or the default directory (the install log records `Ignoring unusable /DIR value`), leaving valid `/DIR` values untouched; two real 2.4.9→3.0.2 upgrades succeeded (19:58 early build 20.28 s; 20:40 final frozen package `6e5b974f…` 6.12 s; user clicked UAC, exit 0) and the post-upgrade smoke test passed 9/9. The acceptance report is [STAGE12_FIX_2_4_9_IN_APP_UPDATE_AND_3_0_2.en.md](docs/STAGE12_FIX_2_4_9_IN_APP_UPDATE_AND_3_0_2.en.md) (Chinese: [阶段12-修复2.4.9应用内更新失败与3.0.2.md](docs/阶段12-修复2.4.9应用内更新失败与3.0.2.md)); stable [v3.0.2](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.2) was released on 2026-12-19 21:52:35 +08 (release id `489128311`, `prerelease=false`, `draft=false`; `latest` now points to `v3.0.2`; release commit `de34e9a`, annotated tag `v3.0.2`; sizes/SHA-256 of the 6 assets and the auto-appended 「### 校验」 table are on the release page and in section 78.3 of [CHANGELOG.en.md](CHANGELOG.en.md)); `Rust CI` run `50495409668` succeeded on release commit `de34e9a`. Stage 13 (3.1.0: one UAC elevation at startup, no PowerShell/cmd windows, two log modes) has been implemented, verified on the real device and reviewed by an independent verifier (2026-12-20): the GUI and `--fix-display` elevate themselves once at startup via `ShellExecuteExW runas`, so driver enable/disable/restart never prompts for UAC again during the session (one `consent.exe` prompt in total, zero on close); device-node operations use native `pnputil`, while `reg`/`schtasks`/capture/ffmpeg/adb all run hidden and tray notifications use a native balloon; the log is compact like 2.x by default (local time, no `[INFO]`/`[DEBUG]` tags, `[native]` diagnostics and mouse-shape details hidden) with a new "完整日志" (verbose log) toggle in Settings (`logVerbose`). Real-device evidence: the extend-mode UAC self-elevation probe passed 21/22 (the only failure was the non-elevated probe's `WM_CLOSE` blocked by UIPI) plus manual window close 5/5; the final exe passed the full e2e suite 163/163; log probes passed 28/28 and 34/34; the GUI stability run was cut short at the user's request (21 minutes, 43 samples, 4 interactions, alive). Acceptance report: [STAGE13_UAC_ELEVATION_WINDOWLESS_LOGS.en.md](docs/STAGE13_UAC_ELEVATION_WINDOWLESS_LOGS.en.md) (Chinese: [阶段13-UAC自提权去窗口与日志两档.md](docs/阶段13-UAC自提权去窗口与日志两档.md)), evidence under `docs/evidence/stage13/`; the 3.1.0 stable release was published on 2026-12-20 03:10:16 +08 ([v3.1.0](https://github.com/Blank2007/DroidExtend/releases/tag/v3.1.0), release id `489368747`, `Rust CI` run `50527994026` success); release facts are in section 5.2 of the report and section 79 of [CHANGELOG.en.md](CHANGELOG.en.md). Stage 14 (3.2.0: the five missing features — in-app update, cable speed test, cursor check and USB driver install) has been implemented, verified on the real device and reviewed by an independent verifier (2026-12-20). Stage 3.0/3.1 returned `E_UNIMPLEMENTED` for five GUI entry points ("Check for updates", "Download and install", "Test the USB cable speed", "cursor check", "Install USB driver") and users reported that 3.0.2 answered "act checkUpdate 未实现" when pressing "Check for updates"; 3.2.0 completes all five, matching the 2.4.9 Python host: `dx-update` grew from a scaffold into a full implementation (WinHTTP, manual redirects + host allowlist, SHA-256/size/MZ/PE checks, `.part` atomic rename, 256 KB progress, cancel, 200 MB cap, `apply_update.ps1` waiting up to 180 s for the current PID to exit -> silent `/SILENT /NORESTART /DIR=<install dir>` -> restart the new exe -> delete installer and script -> `apply_update.log`); about 3 s after start-up the program checks once automatically when "启动时自动检查新版本" (check automatically at start-up) is on (prereleases follow "测试版也算上"), shows a tray balloon, and shows one dialog per version while not streaming; "测一下数据线速度" takes about 6 s (`adb reverse tcp:27199` + `toybox nc` on the phone reporting the byte count), measured 745.9 Mbps (UI probe) / 505.4 Mbps (speed probe) -> suggested caps 559 / 379 Mbps, lowering a higher current cap automatically; "光标绘制检测" reads the 15 system cursors and writes `diagnostics\cursor-report-YYYYMMDD-HHMMSS.zip` (45 shape files + `report.txt` + `profile.json` + the last 400 log lines) and opens the folder; "安装 USB 驱动" looks for the bundled `tools\usb_driver\android_winusb.inf`, which this repository does not ship for licensing reasons, so it prints and opens the official download URL. Evidence: final gates 39 suites / 1458 passed / 0 failed / 4 ignored (fmt / clippy / verify-version / English locale all green; `xtask check` was not re-run in the final round — its first-round failure was the update-install test hanging inside the xtask TMP-isolation directory due to its integrity level, an environment limit, see acceptance report section 4.1); GUI probe `probe_ui_actions_final` 19/19; `probe_linkspeed_final` 8/8; full mirror e2e 163/163; real update chain (3.0.9 test build -> published 3.1.0) measured 27/28 with the only failure being the expected lack of an auto-check log in the old 3.1.0 build; final exe `dx-app-3.2.0.exe` 5,450,240 B (SHA256 `d8b829f3…b002fb`, frozen 2026-12-20 15:32); APK `DroidExtend.apk` 157,987 B (SHA256 `37064405…4fab96`, vc80); Setup `DroidExtend-Setup-3.2.0.exe` 28,322,162 B (SHA256 `74f1c6d5…655ff4`, built and frozen after the README was finalised); the 40-minute stability run was not repeated at the user's request (the Stage 13 early-stopped record stands). Acceptance report: [STAGE14_IN_APP_UPDATE_LINKSPEED_CURSOR_USB_DRIVER.en.md](docs/STAGE14_IN_APP_UPDATE_LINKSPEED_CURSOR_USB_DRIVER.en.md) (Chinese: [阶段14-补齐五个缺失功能：程序内更新测速光标检测与USB驱动.md](docs/阶段14-补齐五个缺失功能：程序内更新测速光标检测与USB驱动.md)), evidence under `docs/evidence/stage14/`, decisions in ADR-016. **3.2.0 stable was released on 2026-12-20 16:57:16 +08** as [v3.2.0](https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.0) (release id `489853263`, `prerelease=false`, `draft=false`; `latest` points to `v3.2.0`; release commit `aad2267`, annotated tag `v3.2.0`; sizes/SHA-256 of the 6 assets and the auto-appended 「### 校验」 table are on the release page and in section 80.3 of [CHANGELOG.en.md](CHANGELOG.en.md)). `Rust CI` failed on release commit `aad2267` because the test `cursor_report_smoke_writes_zip` depended on the developer machine's system cursor bitmaps (run `50604604707`); the test-only fix-forward commit `4819fd4` checks the layout contract from the report dimensions and run `50606353692` succeeded (tag and artifacts unchanged). Two post-release 3.0.9→3.2.0 runs discovered the new version, downloaded 28,322,162 B and verified it, wrote `apply_update.ps1`, handed off and showed UAC (once each), but UAC was not confirmed within the 2-minute window in either attempt (Setup exit code 2), so **the silent install by the 3.2.0 installer itself was not completed on the real device**; the complete silent upgrade chain is covered by 3.0.9→3.1.0 at 27/28 (see acceptance report section 5.2). Stage 15 (3.2.1: icon / tray activation and install-directory clarification) has been implemented and independently verified (2026-12-20) against three issues reported by the user the same day. (1) **Window and tray icons missing** — the root cause was that the `dx-app` exe carried no Win32 icon resource (`ExtractIconExW` returned 0 groups), the tao window created by `dx-shell` never set `WM_SETICON`, and the tray used the generic system icon (`IDI_APPLICATION`); `DroidExtend.ico` was only copied to `{app}` by the installer for shortcuts and Setup, and the program itself never loaded it. 3.2.1 adds `dx-shell/src/icon.rs` embedding `DroidExtend.ico` and loading it at runtime (prefers `DroidExtend.ico` next to the exe, otherwise the embedded copy; builds small / large icons per `SM_CXSMICON` / `SM_CXICON`, sets them with `WM_SETICON` on the window and the tray, falling back to the generic icon only on failure), and `dx-app/build.rs` generates a `.res` from `DroidExtend.ico` at build time and links it into the exe (7 `RT_ICON` + 1 `RT_GROUP_ICON`). Verification: `ExtractIconExW(dist/dx-app-3.2.1.exe,-1)=1`, the 32 / 16 px images extracted from the exe match the ICO frames, the non-elevated probe's `WM_GETICON` small / large icons have RGBA identical to ICO 32 / 16 and differ from the system default icon, and screenshots show the **D** icon in the title bar, taskbar, pinned button and the first cell of the tray overflow popup. (2) **The install directory "hard-coded" and the unknown folder** — the directory is in fact not hard-coded: the ISS default is `DefaultDirName={localappdata}\Programs\{#AppName}` with `UsePreviousAppDir=yes`; a first install uses the default directory, while an existing older version makes the installer reuse the previous install location recorded in the uninstall registry ("Apps & features"). The user has installed to `D:\DroidExtend` since 2026-10-19, and 3.2.0 reused that directory when upgrading — no new directory was created. 3.2.1 adds a note on the first wizard page: 「检测到已安装的旧版本，默认沿用上一次的安装位置（记录在 Windows 的“应用和功能”里，不是写死的路径）。想装到别处请点“浏览”。」 (it never changes the directory the user picks), and drops `checkedonce` from the desktop-icon task, also setting `[Setup] UsePreviousTasks=no` (so the old unticked task state is not inherited), so an upgrade ticks it by default and refreshes the desktop shortcut (with the `gui` argument). (3) **Cannot reopen from a shortcut after minimising to the tray** — the primary instance runs elevated (one UAC self-elevation at startup); once hidden to the tray, a non-elevated second instance started from a shortcut used `FindWindowW` + `ShowWindow` to show the elevated window across processes, which UIPI blocked (`ShowWindow` returned 0, `GetLastError=5 ACCESS_DENIED`), so the window stayed hidden and the second instance exited silently. 3.2.1 adds a named auto-reset event `Local\DroidExtend.Activate` in `dx-shell/src/single.rs` (`ActivateSignal`, `OpenEventW EVENT_MODIFY_STATE` + `AllowSetForegroundWindow(ASFW_ANY)` + `SetEvent`); the primary listens for the event and calls `show_window` (`SW_RESTORE` / `SW_SHOW` + `SetForegroundWindow`, logging `window shown from tray`), and the second instance signals and exits 0 without triggering elevation / UAC. Test hooks `DX_INSTANCE_SUFFIX` (single-instance mutex / event name suffix) and `DX_TEST_AUTO_QUIT_MS` (test only) were added. Evidence: `dx-shell` unit tests 57 passed / 0 failed (including 4 `icon` tests and 6 `single` tests: `activation_event_signal_wakes_the_primary`, `instance_suffix_filters_and_appends`, …); final exe `dx-app-3.2.1.exe` 5,522,944 B (SHA256 `8789a59d…a3c407`, with the v3.2.1 changelog assets, built 2026-12-20 21:50:56); APK `DroidExtend.apk` 157,987 B (SHA256 `cc575668…c45d`, versionCode 81); `DroidExtend.ico` 27,428 B (7 PNG entries: 16/24/32/48/64/128/256); elevated activation probe 17/17 (elevated primary + non-elevated second instance with `gui` → no UAC, window shown again in the foreground, log `window shown from tray`); non-elevated probe ALL_OK (`WM_GETICON` small/large RGBA match the ICO 16/32 frames and differ from the system default; second instance exits 0 in 0.02 s; window restored and foregrounded; final exe `8789a59d…`); tray overflow re-check on the final exe tray overflow popup first cell shows the D icon (re-checked on the final exe `8789a59d…`, screenshot `tray2/crop-overflow.png`); real-device installer upgrade (`D:\DroidExtend` 3.2.0 → 3.2.1: reuse-directory note, desktop shortcut refreshed with `gui`, icons, 3.2.1 starts) real-device upgrade passed (17/17; the first pass without `UsePreviousTasks=no` scored 16/17, 17/17 after the fix): in-place 3.2.0 → 3.2.1 upgrade, `/SILENT` without `/DIR` reused `D:\DroidExtend` and created no new directory, the desktop shortcut parameters changed from empty to `gui`, the exe icon resource count went 0→1, and the upgraded 3.2.1 launched and exited cleanly; full mirror e2e **163/163** (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; 2026-12-20 22:12:53–22:19:04, final exe `8789a59d…`); gates 39 suites / 1465 passed / 0 failed / 4 ignored; fmt / clippy / tests / verify-version / EN all green; the 40-minute stability run was not repeated at the user's request (the Stage 13 early-stopped record stands). Acceptance report: [STAGE15_ACCEPTANCE.en.md](docs/STAGE15_ICONS_TRAY_ACTIVATION_INSTALLER.en.md) (Chinese: [阶段 15 验收报告](docs/阶段15-图标托盘激活与安装目录修复.md)); **the 3.2.1 stable release** is [v3.2.1](https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.1) (published 2026-12-20; release record in acceptance report §5.2). Stage 16 (3.2.2: fixing virtual-screen activation and error messages after a reboot) is implemented and independently verified (2026-12-21), addressing the user report of 2026-12-21 — "开机自动投屏 / 重试失败：驱动操作没有成功：Microsoft PnP 工具", "准备拓展屏失败: vdd: 设备节点存在，但屏幕未激活": the root cause is that 3.1.0 removed the PowerShell windows by changing `vdd.rs` to toggle / restart the driver's device node with plain `pnputil`, while on a node (`ROOT\DISPLAY\0001`, Problem 22) disabled across a reboot by 「退出时彻底关闭虚拟屏」 (`vdd_off_mode=deep`), an elevated `pnputil /enable-device` still returns exit code 1167 "device is not connected" (`Enable-PnpDevice -InstanceId 'ROOT\DISPLAY\0001' -Confirm:$false` recovered the node on the real device in 4.3 s); `pnputil`'s Chinese output is OEM-code-page (GBK) text decoded as UTF-8 (garbled), the GUI's `first_line()` kept only the first non-empty line (the "Microsoft PnP 工具" header) and `display.rs`'s `extend_inner` dropped the `ensure_on` error to report only "设备节点存在，但屏幕未激活". 3.2.2 makes `dx-display`'s `vdd.rs` fall back to a hidden (`CREATE_NO_WINDOW`) PowerShell `Enable-PnpDevice` / `Disable-PnpDevice -Confirm:$false` with status checks when `pnputil` fails and the failure is neither a cancelled UAC prompt (1223) nor "no node" (4) (toggle timeout 30 s, restart 40 s, 7 new unit tests), adds `decode_oem()` in `win32.rs` (`GetOEMCP` + `MultiByteToWideChar`), appends the driver error detail to the final error in `display.rs`, and makes `gui.rs` (`dx-app/src/cli/gui.rs`) use `message_summary()` to merge all non-empty lines into the full reason; no settings change is needed. Verification: elevated extend-mode real-device probe **21/21** (2026-12-21 01:57:37–01:58:10, elevated through `admin_service`, final exe `50723fe4…`): `pnputil /disable-device` creates the disabled state (Problem 22) → `DroidExtend.exe --stream` re-enables the node automatically (log "虚拟屏已重新启用") → extend display `\\.\DISPLAY40` at 1920x1080@60, (-1920,0) → casting starts at +6.5 s, native at +10.0 s, first frame at +10.0 s, stats at +18.5 s "采集 60 fps · 发送 10.0 Mbps · 手机 收 60 fps / 显示 60 fps · 16 ms", display status during the stream `{monitors:2, ours:1, state:ready, vdd_enabled:true, node problem 0 OK}`, audit of 134 samples: 0 visible console windows / 0 new shell child processes, WM_CLOSE exits 0 in 1.0 s with "收尾完成，退出。", and the node returns to Problem 22 after the `deep` shutdown; within the same boot `pnputil /enable-device` succeeded directly (`fallback_used=False`), the cross-reboot 1167 scenario was verified separately on the real device (`pnputil` fails with 1167 + PowerShell `Enable-PnpDevice` succeeds), and the fallback and double-failure paths are covered by unit / integration tests; full mirror e2e 163/163 (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; 2026-12-21 from 01:58:48, exe `50723fe4…` + APK vc82; minor1 scored 18/22 in the first pass because of the user's real boot-autostart scheduled task `\DroidExtend`, which an administrator backed up and temporarily removed, then 22/22 on rerun and the task was restored); the installer only changes its version number, and the 3.2.1 → 3.2.2 silent-upgrade real-device check is passed (20/20; Setup `/SILENT /NORESTART` upgraded `D:\DroidExtend` from 3.2.1 to 3.2.2 in about 3.2 s, registry DisplayVersion 3.2.2, install location `D:\DroidExtend` unchanged, no new directory, desktop shortcut argument `gui`, exe icon resource 1 group, and the installed 3.2.2 launched and exited cleanly); gates 39 suites / 1473 passed / 0 failed / 4 ignored; fmt / clippy / tests / verify-version / EN all green; independent review conditional PASS (BLOCKER 0 / MAJOR 0 / MINOR 2 / OBS 8, see `docs/evidence/stage16/verifier-report.md`); release notes `dist/notes-3.2.2.release.md` (hash in acceptance report section 5.2); the 40-minute stability run was not repeated (Stage 13's early-stopped record stands). Acceptance report: [STAGE16_ACCEPTANCE.en.md](docs/STAGE16_FIX_CROSS_REBOOT_VDD_ENABLE_AND_ERRORS.en.md) (Chinese: [阶段 16 验收报告](docs/阶段16-修复跨重启后虚拟屏无法启用与错误信息.md)); **the 3.2.2 stable release** is [v3.2.2](https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.2) (released 2026-12-21 02:36:43 +08, release id 490295141, release commit `18782e7`, CI run 50664141996 success; release facts in acceptance report section 5.2).

---

## Known limitations (3.3.0)

3.3.0 keeps the 3.0.0 Rust GUI host (`rust/`). These are the places where it differs from 2.4.9 or has not been verified yet:

* **3.0.2 / 3.1.0 must install a current release manually once**: in-app updates ("Check for updates" / "Download and install") only exist from 3.2.0 on; if you are on 3.0.2 or 3.1.0, download the current `DroidExtend-Setup-3.3.0.exe` from [Releases](https://github.com/Blank2007/DroidExtend/releases) and install it once, and in-app updates work from then on (in-app updates exist since 3.2.0, so 3.2.0 → 3.2.1 → 3.2.2 → 3.3.0 goes through the in-app updater). The 3.2.0 exe grew from 4.90 MB to 5.45 MB (the updater, speed test, cursor check and driver handling); the 3.2.1 exe is 5,522,944 B (about 5.52 MB) and the APK 157,987 B (versionCode 81); the 3.2.2 exe is 5,573,632 B (about 5.57 MB, SHA256 `50723fe4…37649`) and the APK 157,987 B (versionCode 82); the 3.3.0 exe is 5,668,352 B (about 5.67 MB, SHA256 `219a782a…71187b`) and the APK 162,083 B (versionCode 84, SHA256 `d34c8763…f4907c`).
* **Update verification has no code signing and no result receipt**: in-app updates rely on the GitHub API `sha256` field and the checksum table in the release body (plus byte count and `MZ`/PE checks) — **if any check fails it does not install**. The project has no code signing certificate (the installer remains unsigned) and no install result receipt (`apply_update.log` stays in the update directory); those remain follow-ups under ADR-008.
* **The IE system proxy does not support PAC**: the updater tries environment variables > the IE system proxy (`WinHttpGetIEProxyConfigForCurrentUser`) > direct; a PAC (auto-config) script is not evaluated, so set `HTTP_PROXY` / `HTTPS_PROXY` or use a direct connection if needed.
* **"Test the USB cable speed" needs `toybox nc` on the phone**: the probe takes about 6 s (`adb reverse tcp:27199`, the phone answers with `toybox nc 127.0.0.1 27199`) and fails on trimmed ROMs without `nc`; measuring while streaming warns that the result is lower — stop the stream first for an accurate number.
* **The USB driver is not bundled**: for licensing reasons the program does not ship Google's USB driver (it would need `tools\usb_driver\android_winusb.inf`, absent from this repository); "Install USB driver" prints and opens the official download URL `https://developer.android.com/studio/run/win-usb` and suggests setting the phone's USB mode to 「传输文件 / MTP」 (file transfer / MTP); if a bundled driver exists it runs `pnputil /add-driver <inf> /install` hidden.
* **UAC and upgrade boundaries**: Since 3.1.0 the GUI requests administrator rights exactly once at startup (`ShellExecuteExW runas`; cancelling or failing shows a message box and exits with code 1); the installer still uses `PrivilegesRequired=admin`, so installing itself still shows one UAC prompt. Stage 13 verified GUI startup self-elevation on the real device (one `consent.exe` prompt, then zero during the whole extend-mode session and zero on close); the Stage 13 installer differed from 3.0.2 only in AppVer and the embedded README, and a real install/upgrade/uninstall was not re-run (3.0.2 exercised two real 2.4.9→3.0.2 upgrades); the 3.2.0 installer reuses the same script (version and embedded README updated); silent upgrades 2.4.9→3.0.2 and 3.0.9→3.1.0 have been exercised; two post-release 3.0.9→3.2.0 runs discovered the new version, downloaded 28,322,162 B and verified it, wrote `apply_update.ps1` and showed UAC, but UAC was not confirmed within the 2-minute window in either attempt (Setup exit code 2), so **the silent install by the 3.2.0 installer itself was not completed on the real device** (the 3.2.0 Setup shares the 3.1.0 Inno script and differs only in AppVer and the embedded README; see acceptance report section 5.2). Stage 15 adds: after the primary instance is hidden to the tray, a non-elevated second instance started from a shortcut wakes the elevated primary through the named event `Local\DroidExtend.Activate` (`AllowSetForegroundWindow(ASFW_ANY)` + `SetEvent`, no UAC, no cross-process `ShowWindow`); the install directory is not hard-coded — a first install defaults to `%LOCALAPPDATA%\Programs\DroidExtend`, an existing older version reuses the previous install location recorded in "Apps & features" (uninstall registry) and the first wizard page says so, and "Browse" still changes it; the desktop-shortcut task is ticked by default on upgrade and refreshes the shortcut with the `gui` argument (`[Setup] UsePreviousTasks=no` stops the old unticked state being inherited, and `desktopicon` drops `checkedonce`); since 3.2.1 `DroidExtend.exe` carries Win32 icon resources (window, taskbar, tray and file icon); the Stage 15 real-device installer upgrade (3.2.0 → 3.2.1) real-device upgrade passed (17/17; the first pass without `UsePreviousTasks=no` scored 16/17, 17/17 after the fix): in-place 3.2.0 → 3.2.1 upgrade, `/SILENT` without `/DIR` reused `D:\DroidExtend` and created no new directory, the desktop shortcut parameters changed from empty to `gui`, the exe icon resource count went 0→1, and the upgraded 3.2.1 launched and exited cleanly. Stage 16 adds: the installer only changes its version number for 3.2.2 (ISS `AppVer` 3.2.2), and the 3.2.1 → 3.2.2 silent-upgrade real-device check is passed (20/20; Setup `/SILENT /NORESTART` upgraded `D:\DroidExtend` from 3.2.1 to 3.2.2 in about 3.2 s, registry DisplayVersion 3.2.2, install location `D:\DroidExtend` unchanged, no new directory, desktop shortcut argument `gui`, exe icon resource 1 group, and the installed 3.2.2 launched and exited cleanly); startup, elevation and tray behaviour of 3.2.2 are inherited from 3.2.1.
* **The Rust crate licence list is still missing**: `第三方组件许可.txt` lists only the main third-party components (VDD, nefcon, FFmpeg, adb, R8/D8, WebView2, Inno Setup and the unused ones); it does not include a full Rust crates licence report (`cargo metadata` / `cargo deny`).
* **Multi-finger touch and lock-screen scenarios were not verified on a real phone**: the multi-finger rejection and lock-screen limits from Stage 6 are covered only by loopback and unit tests; the Win32 `SendInput` rejected / swallowed branches were reviewed only at source level. Touch authentication defaults to `compat` (the old 2.4.9 APK can still connect); `strict` rejects the old APK's touch.
* **Autostart and the non-elevated mode**: on a normal launch the program is already elevated, so enabling autostart creates the scheduled task via `schtasks /Create /SC ONLOGON /RL HIGHEST`; in `--no-elevate` / `DX_NO_ELEVATE` non-elevated mode `schtasks` returns `Access is denied` and it falls back to the current-user `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` key, logging it, and removes it when disabled; a foreign entry (pointing to another copy) is kept and logged, not removed.
* **First tap after closing and reopening the touch channel triggers reconnect**: the Android `InputClient` only discovers that the old connection is broken when a write fails, so the first tap after re-enabling touch triggers the reconnect (that tap does not take effect) and subsequent taps work normally; the 3.0.0 APK behaves the same (identical `classes.dex`), so this is not a 3.1.0 regression.
* **Full real-device testing and remaining boundaries**: Stage 13 ran the full mirror real-device e2e suite on the final exe `a3d1daaf…` and passed 163/163 (2026-12-20: mirror60 47/47, mirror30 24/24, mirror120 23/24 on the first round then 24/24 standalone, auto 26/26, ui 20/20, minor1 22/22); the extend-mode UAC self-elevation probe passed 21/22 (the only failure was the non-elevated probe's `WM_CLOSE` blocked by UIPI) plus manual window-close teardown 5/5, with exactly one `consent.exe` prompt in total, zero on close, and no console/shell windows; log probes passed 28/28 and 34/34; Stage 13's GUI stability run stopped early at 21 minutes at the user's request (1260 s / 2400 s, 43 samples, 4 interactions OK, alive, RSS 27.15 MB) and **did not complete the full 40 minutes** (Stage 11 did pass one 40-minute run: started 16:44:40, 2403.8 s, samples 80, evidence `docs/evidence/stage11/real-device/stability/`); Stage 14 ran the final gates (39 suites / 1458 passed / 0 failed / 4 ignored; fmt / clippy / verify-version / English locale all green; `xtask check` was not re-run in the final round — its first-round failure was the update-install test hanging inside the xtask TMP-isolation directory due to its integrity level, an environment limit), the GUI automation probe `probe_ui_actions_final` 19/19 (auto and manual check, cursor report zip with 15 cursors / 47 entries / 45 shapes, USB driver message and URL with the opened Edge window closed, linkspeed 93.24 MB/s = 745.9 Mbps → 559 Mbps), `probe_linkspeed_final` 8/8 (63.18 MB/s = 505.4 Mbps → 379 Mbps with the automatic cap in a single log line), the full mirror e2e suite 163/163 (15:49–15:55) and the real update chain 3.0.9 test build → 3.1.0 measured 27/28 (the only failure being the expected lack of an auto-check log in the old 3.1.0 build, not a defect) on the final `dx-app-3.2.0.exe` (5,450,240 B, SHA256 `d8b829f3…b002fb`); two post-release 3.0.9→3.2.0 runs completed discovery, download/verification, handoff and the UAC prompt, but UAC was not confirmed within the 2-minute window (Setup exit code 2, nothing installed; attempt 2 scored 23/28), so the silent install by the 3.2.0 installer itself was not completed on the real device; the 40-minute stability run was not repeated at the user's request (the Stage 13 21-minute record stands); multi-finger touch, lock screen / incoming-call interruption and the Win32 `SendInput` abnormal branches retain the Stage 6 unverified boundary; Stage 15 verified the icon resources on the final exe `dx-app-3.2.1.exe` (5,522,944 B, SHA256 `8789a59d…a3c407`): `ExtractIconExW` returns one icon group and the extracted 32 / 16 px images match the ICO frames, the non-elevated probe's `WM_GETICON` icons have RGBA identical to ICO 32 / 16 and differ from the system default icon, and the first cell of the tray overflow popup shows the **D** icon; the elevated activation probe passed 17/17 (elevated primary + non-elevated second instance with `gui` → no UAC, window shown again in the foreground, log `window shown from tray`), non-elevated probe ALL_OK (`WM_GETICON` small/large RGBA match the ICO 16/32 frames and differ from the system default; second instance exits 0 in 0.02 s; window restored and foregrounded; final exe `8789a59d…`), tray overflow re-check on the final exe tray overflow popup first cell shows the D icon (re-checked on the final exe `8789a59d…`, screenshot `tray2/crop-overflow.png`), full mirror e2e **163/163** (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; 2026-12-20 22:12:53–22:19:04, final exe `8789a59d…`), final gates 39 suites / 1465 passed / 0 failed / 4 ignored; fmt / clippy / tests / verify-version / EN all green, real-device installer upgrade (3.2.0 → 3.2.1: reuse-directory note, desktop shortcut refreshed with `gui`, icons and 3.2.1 start) real-device upgrade passed (17/17; the first pass without `UsePreviousTasks=no` scored 16/17, 17/17 after the fix): in-place 3.2.0 → 3.2.1 upgrade, `/SILENT` without `/DIR` reused `D:\DroidExtend` and created no new directory, the desktop shortcut parameters changed from empty to `gui`, the exe icon resource count went 0→1, and the upgraded 3.2.1 launched and exited cleanly, and `dx-shell` unit tests 57 passed / 0 failed (including 4 `icon` and 6 `single` tests); the Stage 15 40-minute stability run was not repeated at the user's request (the Stage 13 21-minute early-stopped record stands, with no PASS claim). Stage 16 verified with the final exe `dx-app-3.2.2.exe` (5,573,632 B, SHA256 `50723fe4…37649`): elevated extend-mode real-device probe **21/21** (disabled node Problem 22 → re-enabled automatically and cast at 1920x1080@60, first frame +10.0 s, stats 60 fps / 10.0 Mbps, audit of 134 samples 0 visible console windows / 0 new shell child processes, node back to Problem 22 on close; the cross-reboot 1167 fallback was verified separately on the real device and covered by unit tests), full mirror e2e 163/163 (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; 2026-12-21 from 01:58:48, exe `50723fe4…` + APK vc82; minor1 scored 18/22 in the first pass because of the user's real boot-autostart scheduled task `\DroidExtend`, which an administrator backed up and temporarily removed, then 22/22 on rerun and the task was restored), final gates 39 suites / 1473 passed / 0 failed / 4 ignored; fmt / clippy / tests / verify-version / EN all green, independent review conditional PASS (BLOCKER 0 / MAJOR 0 / MINOR 2 / OBS 8, see `docs/evidence/stage16/verifier-report.md`); the Stage 16 40-minute stability run was not repeated (the Stage 13 21-minute early-stopped record stands, with no PASS claim).
* **Stage 17 real-device verification and boundaries**: the 3.3.0 exe `fcdebe87…` + APK vc83 passed the full mirror e2e suite **163/163** (2026-12-21 23:00:59–23:06:59: mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22 — the real autostart task `\DroidExtend` was temporarily removed for minor1 and restored afterwards) and the real-device probe `verify_330b` 46/46 (four live metrics and capture-GPU readout on the main window, switching between the NVIDIA / AMD capture cards, 12 taps with 0 behind while touch was off, toggling touch mid-stream and adding/removing the reverse mapping); 17b passed on the exe `C89D4D64…` (5,662,720 B) + APK vc84: `quick17b` (`capture_gpu=1|AMD Radeon(TM) 610M` + `hevc_amf` + mirror 60) captures through ddagrab and shows a picture (log: "ddagrab 采集已开始 2560x1600@60", "编码器 hevc_amf / 采集 ddagrab", "采集显卡: AMD Radeon(TM) 610M", "first frame rendered"), the main window shows "虚拟显示器 - · AMD Radeon(TM) 610M" before streaming and "\.\DISPLAY1 · AMD Radeon(TM) 610M" plus "采集 61 fps / 发送 6.4 Mbps / 手机 60 fps / 上屏 21 ms" while streaming (screenshots `D:\probe_test\stage17\quick17b\01_main_before.png`, `02_main_stream.png`); the Android auto-exit probe T1 measured 5.41 s / 5.43 s from Stop to the phone app leaving the foreground (two runs agree), and the user confirmed real-device testing on 2026-12-22; the final delivered exe `219a782a…` (5,668,352 B) differs from `C89D4D64…` only in embedded text (including the MITNC-1.0 licence notice), date and two equivalent code spellings (same functional code, no further real-device run); the APK was rebuilt because `Terms.java` changed its licence text (still vc84, `d34c8763…`, not re-installed on a device); since 3.3.0 the project licence is MITNC-1.0 (MIT + NO CLAUDE, see section 9); the 40-minute stability run was not repeated; the NVIDIA Control Panel cannot see the virtual display because of a platform limitation (see the FAQ).
* **The `STAGE` constant is still 7 / `gui-app-integration`**: this is a historical value; `--version` prints `DroidExtend 3.3.0 (stage 7: gui-app-integration)`.

---

## System requirements

| | |
|---|---|
| **PC** | Windows 10 / 11, 64-bit. The host is a native Rust program and since 3.0.0 the installer carries no Python runtime (and no `_internal\`); the interface is still drawn by the Edge WebView2 runtime; Windows 11 has it already, and on a Windows 10 machine without it the program says so at start-up and opens the download page — one install and it is done |
| **Phone** | Android 5.0 (API 21) or newer, a USB cable that carries data (many charging cables only charge), USB debugging turned on |
| **GPU** | NVENC on NVIDIA cards, AMF on AMD cards; with neither, ffmpeg's libx264 encodes on the CPU — it works, at a lower frame rate |
| **Python** | Not needed (since 3.0.0 the installer carries no Python runtime; since 3.0.1 building the APK / exe / installer and releasing all run through `cargo xtask`, and the repository contains no Python development tools) |
| **Not needed** | No app to install by hand (the program pushes `dist/DroidExtend.apk`), no Wi-Fi, no shared subnet, no root |

---

## 0. Install (recommended — just keep clicking Next)

Double-click **`DroidExtend-Setup-<version>.exe`** → keep clicking "Next" all the way through.
**The very first page is "Select install location"**: on a first install it defaults to the directory below and you click "Browse…" next to it to put it somewhere else. If an older version is already installed, the wizard reuses the previous install location recorded in "Apps & features" (it is not a hard-coded path) and says so on the first page: 「检测到已安装的旧版本，默认沿用上一次的安装位置（记录在 Windows 的“应用和功能”里，不是写死的路径）。想装到别处请点“浏览”。」 (an older version was detected; the previous install location recorded in Windows "Apps & features" is reused by default — it is not a hard-coded path; click "Browse" to install elsewhere) — "Browse…" still changes it.

* A first install goes to `%LOCALAPPDATA%\Programs\DroidExtend` by default (changeable); when an older version is found the previous install location is reused (see above), and the installer **asks for administrator
  rights once** (a single UAC prompt) — after that it works immediately
* Creates Start menu and desktop shortcuts automatically (on an upgrade the desktop-shortcut task is ticked by default and refreshes the shortcut with the `gui` argument); to remove it, click **卸载 DroidExtend** in the Start menu
* The installer is about 28 MB (since 3.0.0 without the Python runtime and `_internal\`) and already packs ffmpeg, adb, the virtual display driver files and the phone app APK,
  so **there is nothing else to prepare after installing**
* Since 3.0.0 the installed `DroidExtend.exe` is the Rust GUI host (renamed from `dx-app-<version>.exe`); the Start menu, desktop shortcuts and autostart all launch it with the `gui` subcommand. An upgrade does not run the old uninstaller: the installer first ends a running `DroidExtend.exe`, sets `UninstallLogMode=overwrite` so the old 2.4.9 uninstall log (with its catch-all deletes such as `{app}\*`) is discarded and uninstalling after an upgrade no longer removes settings, and uses `[InstallDelete]` to remove the legacy `_internal` / `_runtime` directories; the `settings.json` backup is defensive (restored afterwards if missing); it also removes the old autostart entries (the scheduled task `DroidExtend` and the registry `Run` value), and the program itself rewrites any old autostart command that lacks `gui`; since 3.2.1 the installed `DroidExtend.exe` carries its own Win32 icon resources (window, taskbar, tray and exe file icon), and the desktop-shortcut task no longer uses `checkedonce` and `[Setup] UsePreviousTasks=no` prevents inheriting an old unticked task state, so an upgrade ticks it by default and refreshes the shortcut with the `gui` argument
* Since 3.2.1 the install directory is not hard-coded: `DefaultDirName={localappdata}\Programs\{#AppName}` with `UsePreviousAppDir=yes` — a first install uses the default, an existing older version reuses the previous install location stored in the uninstall registry ("Apps & features"), and the wizard's first page shows the `cn.SelectDirReuse` / `en.SelectDirReuse` note when the reused directory equals the previous install directory (it never overrides a directory the user picks)
* Since 3.0.2 the installer is compatible with the old argument passed by 2.4.9's in-app updater: that updater passes `/DIR=D:\`, which Inno Setup rejects because a drive root is not a valid install path; `InitializeWizard` in the 3.0.2 installer detects the unusable `/DIR` value and falls back to the previous install path (read from the uninstall registry key) or the default directory, logs `Ignoring unusable /DIR value`, and leaves valid `/DIR=` values untouched
* Uninstalling keeps `settings.json`, logs and user data by default — including after an upgrade install; only running the uninstaller with `/DELETEUSERDATA` removes them. The virtual display driver is always kept and has to be uninstalled separately from Device Manager
* The 2.4.9 installer (about 41 MB) stays available at [v2.4.9](https://github.com/Blank2007/DroidExtend/releases/tag/v2.4.9) if you need to install it back over 3.0.0

> The installer only writes files into your user directory — **it leaves the system alone**. It still asks for
> administrator rights once because the program has to write adb's temporary files inside its own folder,
> which plain user rights cannot do when it lives under `Program Files`. The virtual display driver is a
> separate, system-level component: it is installed from **≡ → Settings → Devices → Install / repair**
> (see step 1 below); since 3.1.0 the program has already requested administrator rights at startup, so installing the driver does not pop another UAC prompt.

---

## 1. Quick start (three steps)

### 1. Install the virtual display driver (once)

**If you used the installer**: open DroidExtend and click "**Yes**" once on the UAC prompt at startup (no further UAC prompts for the rest of the session) → click **≡** at the right end of the title bar → **Devices** on the left → **"Install / repair"**.

**If you're using the portable build**: double-click **DroidExtend.exe** and likewise click "**Yes**" on the startup UAC prompt; running **`安装虚拟显示器驱动.bat`** from an elevated command prompt also works.

About 10 seconds later, `device ROOT\DISPLAY\0001  status=OK` appearing in the log means it worked.

Once it is installed, the **Display** row on the same page spells out the mode the virtual screen is running
(for example `\\.\DISPLAY24 · 2560 × 1700 @ 120 Hz`); the grey detail line on the main window shows the
same name. If the driver is installed but the device node was switched off by the previous exit
("off for real"), the start-up log says so — press **"Install / repair"** on that page and it comes back,
no reinstall needed. To take the driver out of the system completely: **≡ → Settings → Devices →
**"Uninstall"**. That deletes the driver package and the device node and keeps both the resolution table in
`C:\VirtualDisplayDriver` and all of your settings.

> Windows does not let any program conjure a display out of thin air: you have to install a kernel-level virtual
> display driver (IDD). This project uses the open-source **Virtual Display Driver 25.7.23**, which is signed and
> verified on a real machine here — no need to disable Secure Boot and no need to turn on test mode.

### 2. Plug the phone in and turn on USB debugging

* Settings → About phone → tap "Build number" 7 times to unlock developer options
* Developer options → turn on **USB debugging** and **Install via USB**
* Plug in the cable; when the phone asks "允许 USB 调试吗？" ("Allow USB debugging?"), tap **Allow**

### 3. Double-click `DroidExtend.exe`

**If you used the installer**, just open DroidExtend from the Start menu / desktop — don't worry about where the
exe lives.

In 3.0.0 `DroidExtend.exe` is the Rust GUI host: it starts with an explicit `gui` subcommand, and a direct
double-click or launch flags such as `--minimized` enter the GUI implicitly.

Pick your resolution and frame rate in the window, then click **▶ 开始投屏** (Start casting).
The first run installs the APK onto the phone and launches it automatically; a few seconds later the phone is a
second screen.

> Since 1.8.5 every `开始投屏` (Start casting) first compares the version of the app on the phone with the one
> shipped here: if the phone's copy is older you are asked whether to update it. Answer "no" and casting still
> works, only the two ends may disagree. To install every time, tick
> **≡ → Settings → Devices → 「每次重新安装手机端 APK」** (reinstall the phone app every time). The **Display**
> row on the same page names the screen being streamed, and the grey line on the main window adds the capture
> GPU: which adapter grabs the picture and which one encodes it. A backdrop baked into a cursor -- the black
> square around the I-beam in Windows search -- is recognised and removed by the capturer itself; if a cursor
> still looks wrong, **≡ → Settings → Devices → Diagnosis and tools → 「光标绘制检测」** (cursor check) writes
> a zip report you can send back (`<data dir>\diagnostics\cursor-report-YYYYMMDD-HHMMSS.zip`, with 45 cursor shapes, `report.txt`, `profile.json` and the last 400 log lines); the report folder opens automatically.

> `DroidExtend.exe` is the portable main program; since 3.0.0 it is a single Rust executable and no longer needs
> the `_internal\` runtime folder next to it. `启动 DroidExtend.bat` merely launches the same program as
> `DroidExtend.exe gui` — it needs no Python either, and if the exe ever gets blocked by antivirus, double-clicking
> the bat does exactly the same thing.

> ⚠️ **If you're not using the installer, don't run the exe from inside an AI coding session's workspace
> directory.**
> The sandbox in such sessions blocks processes whose "program image lives under the workspace directory" from
> calling the display configuration APIs: the very same probe program returns `CDS_TEST rc=-1 / SDC_VALIDATE rc=5`
> when placed inside the workspace and `rc=0 / rc=0` when copied to any directory outside it (say `C:\Temp\probe`).
> The symptom is the log repeatedly filling with `激活显示器 attach rc=-1` (activate display attach rc=-1) and
> `attach 未生效，改用扩展拓扑 rc=5` (attach had no effect, falling back to the extend topology rc=5), after which
> the status turns to `出错` (error).
> The installer and manually copied builds both live outside the workspace and **do not have this problem**; the
> restriction also disappears once the AI session is closed, after which the exe runs from anywhere.
> (Since 3.0.0 the host is `DroidExtend.exe` itself and there is no Python interpreter outside the workspace any more; if you put that exe inside an AI session's workspace directory, the same restriction can apply — keep it outside the workspace.)

---

## 2. The interface

The title bar is the native Windows one — dragging, snapping, moving across monitors, DPI changes, the
title-bar context menu and the maximise animation are all the system's own behaviour. Only the few dozen
pixels on the left (a **D** mark, `DroidExtend`, `安卓拓展屏`, the version) are painted by the program;
minimise / maximise / close and the **≡** button (opens settings) are page buttons on the right. 2.3.0
removed the menu entirely: ≡ opens the settings page itself, and everything the menu used to hold lives in
the navigation column on its left.

The window is an ordinary Windows window: resizing from any of the eight edges, Aero Snap against screen
edges, dragging to the top to maximise, double-clicking the title bar to restore, Win+arrow keys, the
title-bar context menu and the minimise / restore animations are all handled by the system (restored in
2.4.4). The rounded corners are cut by DWM in the system style, and the one-pixel outline around the
window follows the light / dark theme.

Since 2.4.2 the interface is no longer drawn by Tk: it is HTML/CSS rendered by the WebView2 that ships
with Windows. Tk's home-grown controls only reached about eighty percent of that design, and the last
twenty percent (font weights, spacing, translucency, anti-aliased corners) was patch after patch; one
replacement settled all of it.

The main window is one page from top to bottom, with no dividers -- five blocks separated by whitespace:

1. **Status line**: a green dot, the state (`就绪` / `已连接` / `投屏中`) and the device (e.g. `24091RPADC · d1de99c4`, refreshed when a cable goes in or out); four live metrics on the right -- capture fps, send Mbps, phone fps, display ms (the last one in green). Since 3.3.0 these four refresh live from the actual session (3.2.x left them at `-`); when nothing is streaming they show `-`.
2. **Picture**: resolution / refresh rate and frame rate / bitrate Mbps, three dropdowns, applied immediately; choosing "custom" adds a width x height row underneath.
3. **Current configuration** (e.g. `h264_nvenc · VBR · 2560x1600@120`) and **Start / Stop**.
4. **One grey detail line**: the virtual display path (e.g. `\.\DISPLAY24 · 2560 × 1600 @ 120 Hz · right`) and the capture GPU (which adapter is grabbing the picture; since 3.3.0 shown live, e.g. `\.\DISPLAY1 · NVIDIA GeForce RTX 5070 Laptop GPU`). Switches such as "show mouse pointer" and "capture GPU" live on the Device page of the settings (the capture GPU is selectable since 3.3.0).
5. **Log card**: copy / save as / clear / expand (expanding fills the whole window).

Clicking ≡ neither drops a menu nor opens a second window -- it **swaps the content area in place**: eight nav entries on the left (Picture / Encoding / Device / Start-up / Notifications / Appearance / Manual / About), "←" top left and "Done" top right. The window size is whatever you make it and never changes on its own when you switch pages -- a page with more content simply scrolls.

The settings on that page are grouped by:

| Item | Description |
| --- | --- |
| **Mode** | `拓展屏` (extend): create a new virtual display and grow the desktop; `镜像` (mirror): duplicate an existing display as-is |
| **Resolution / refresh rate** | The virtual display's real mode. **The menu lists exactly the modes the virtual display driver has** — the driver builds its mode table from every `<resolution>` row in `vdd_settings.xml` (11 of them here, × 30/60/90/120/144 Hz), and Windows rejects anything outside that table with `DISP_CHANGE_BADMODE`. Custom width and height still work |
| **Frame rate fps** | Encoding frame rate, 24 ~ 144. **What actually gets used is the smaller of your setting and the phone's panel rate**: when the phone can only present 120 frames a second, sending 144 just piles up into stutter. From 1.7.0 on this is aligned automatically, and the log says "编码帧率 144 → 120 fps" |
| **Bitrate cap Mbps** | Upper bound on the encoding bitrate; under VBR it's a ceiling, not a constant |
| **Rate control** | `VBR` (quality first — a static desktop uses almost no bandwidth) / `CBR` (constant bitrate, steadier on fast-moving content) |
| **Quality Q** | Lower is better quality and higher bitrate. Default `20`; `18~20` is essentially visually lossless, and from `24` up you can see blocking. For a sharper 120 fps picture try `17` (measured: 15.8 -> 20.1 Mbps, latency unchanged) |
| **Encoder** | Every entry is **actually test-encoded** before it is offered. Available here: `h264_nvenc` / `hevc_nvenc` / `av1_nvenc` (NVIDIA), `h264_amf` / `hevc_amf` (AMD), `libx264` / `libx265` (pure CPU fallback). Ones that are compiled in but cannot run on this machine (`*_qsv` and `av1_amf` here) are removed from the menu, and the log says so |
| **Capture** | `auto` tries **native low latency** first (the bundled `tools\native\DroidCapture.exe`: Desktop Duplication API, zero-copy into NVENC, no ffmpeg needed), then ddagrab, then gdigrab. Native is the default since 2.0.0 and it **draws the mouse pointer itself**: the cursor shape desktop duplication hands over rides in as a second video-processor input composited through an alpha stream in the same blit, with no extra copy, so position, shape and alpha edges match the desktop and "show the mouse pointer" works on either path. Since 2.1.0 the native path encodes H.264 or HEVC: pick `hevc_nvenc` and the capturer switches its codec, while the phone changes decoder from the encoder name in the handshake note (HEVC keyframe types and the VPS/SPS/PPS parameter sets are handled)
| **Capture GPU** | Selectable since 3.3.0: `自动（推荐）` (Auto, recommended) or a specific capture card (the dropdown lists every detected card). The old ddagrab could only see one card on a two-GPU machine and fell back to gdigrab when both cards had an output of the same size; since 1.8.5 every card's outputs are probed, and since 3.3.0 you can pick which card captures (takes effect on the next stream start; the start-up log says `采集显卡: 显卡0 "NVIDIA …"（输出 #1） ／ 编码: NVIDIA 显卡的 NVENC` — capture GPU / encoder) |
| **APK version (read-only)** | The app on the phone is compared with the bundled APK by versionCode; an older phone side asks once for confirmation (see the previous section) |
| **Screen position** | Place the virtual display to the right / left / above / below the primary screen |
| **Test the USB cable speed** | Measures how many Mbps this cable can actually do and clamps the bitrate cap to a safe value (stop the stream first for a more accurate reading) |
| **Stop** | Stops the stream and **removes the virtual display from the system** (see below) |

The status line shows live stats: `采集 120 fps · 发送 15.3 Mbps · 手机 收 120 fps / 显示 120 fps · 15 ms`, and the log card records every start, connection, capture and statistics round
(phone connected / encoded / frames sent / frames dropped).

### Touch control

The image on the phone **can be touched directly** — touch points, swipes and scrolls are all injected into Windows
as real mouse events:

| Gesture | Effect |
| --- | --- |
| One-finger tap | Left click |
| Two taps in a row | Left double click |
| One-finger drag | Left-button drag (must clear the dead zone first, see below) |
| One-finger hold for half a second | Right click |
| Two-finger vertical swipe | Scroll wheel |
| Two-finger quick tap | Right click |

**Double click**: Windows only calls two clicks a double click when both land inside the same
4 × 4 pixel box — a number sized for a mouse, which a fingertip can never hit. So the host
**snaps the second press onto the first** (using the system's double-click time, half a second by
default, with a tolerance of about 58 px), and the phone releases a tap at the point it went down
rather than wherever the finger had drifted to. Three taps in a row work too.

**Touch dead zone**: a finger always wobbles a few pixels as it lands, and ignoring that makes
**every click arrive as a tiny drag**. So a one-finger move has to clear the system's own touch
threshold before it counts as a drag — until then not a single move event is sent. If the finger
moves during the half-second hold, the long press is cancelled and becomes a drag instead.

**Drags are paced to the frame rate**: position updates go out at most once every 16 ms (one frame
at 60 fps) — a move faster than the next frame is one nobody can see, so the stale intermediate
positions are dropped and **only the newest one is sent** (the host likewise injects only the newest
one). But **not one event is ever dropped** — down, up, right click and scroll all get through.

It runs over a **second adb reverse tunnel** (`tcp:27184`), so it never interferes with the video. The phone
normalizes touch points against the image's aspect ratio and sends 9-byte records; the host injects them with
`SendInput` in **absolute coordinates across the whole virtual desktop** — so when a touch lands on the virtual
display, Windows treats it as a real mouse on that display.

Since 3.3.0 the `tcp:27184` reverse tunnel only exists while 「手机触摸控制电脑」 (phone touch controls the PC) is ticked:
clearing the box removes it and ticking it again rebuilds it. Before, the tunnel stayed up while the host stopped
listening, so taps on the phone made `InputClient` reconnect repeatedly and hold up USB for about 2 seconds, stalling
the video for about 1 second (the `behind` lines in the log); taps made while touch is off are not queued and are not
replayed after touch is turned back on.

Since 3.0.0 this tunnel and the injection service are handled by the Rust `dx-input`: authentication defaults to
`compat` (the old 2.4.9 phone APK can still connect), `strict` accepts only new clients with the
challenge-response handshake (touch from the old 2.4.9 APK is rejected and logged), and `off` disables
authentication; gesture rules are unchanged from 2.4.9.

> Coordinates are normalized against the **entire virtual desktop**, and the program sets per-monitor DPI awareness
> at startup accordingly; so even if you set Windows scaling above 125%, touch points still line up.

> Do not want the phone driving the PC? There is a **"phone touch controls the PC"** box on the right
> (since 1.9.0) that can be cleared and ticked again mid-stream: clearing it only closes the touch tunnel
> (since 3.3.0 together with the `tcp:27184` reverse mapping) -- the picture keeps running, nothing reconnects,
> nothing stutters, and tapping the phone no longer stalls the picture for about a second (taps while touch is off
> do not take effect and are not replayed later).

### Streaming starts by itself after boot

Tick both **Start with Windows** and **Start streaming after boot** (ticking the second ticks the first), and
the program comes up in the background at logon and starts waiting for the phone:

* **The wait is yours to choose**: 30 s / 60 s / 2 min / 5 min / keep waiting, **60 s** by default
* When the phone turns up it starts by itself and tries to wake the phone screen (with a PIN set the picture
  stays black until you unlock it)
* If it never turns up, or a step fails on the way, a **Windows notification** says so (a tray balloon when
  there is a tray icon) instead of a lone message box nobody is there to see

While it waits the **virtual screen is not put on the desktop at all** (since 2.1.1): `adb devices` has to
see a phone first, and only then does the screen go up. During those minutes without a phone the desktop no
longer gains an extra screen and loses it every five seconds, and the pointer is not dragged to the far side.

Pressing `开始投屏` (Start) or `停止` (Stop) by hand makes it stand down at once. A round that found
nothing (say 60 seconds) can always be followed by starting by hand as usual.

### Notifications (Windows notification centre, since 1.9.1)

The **Notifications** page in settings holds one master switch and one box per kind of news:

* the stream has started (the automatic start after boot)
* also notify when I press Start myself (**off by default** -- a balloon about the button you just
  pressed is noise for most people)
* the stream failed or broke off
* driver installed / turned on / removed
* a newer version of the program exists
* the phone app needs updating
* everything else (waiting for the phone, cable speed tests, ...)

Everything is on by default except the manual-start one. Notifications still arrive with the window
in the tray, which is the point: with the stream starting by itself at boot, nobody is watching the
window. **Send a test notification** on the same page tells you at once whether it works; when it
does not, the usual cause is Windows itself -- notifications for this app switched off, or Focus
Assist on. The same page links straight to **Windows notification settings...**.

### Screen direction, the settings button and auto exit (phone side)

These entries in the phone's display settings exist for tablets and everyday use (since 1.8.6 / 3.3.0):

* **Screen direction**: follow the tablet / always landscape / always portrait. A tablet defaults to
  "follow the tablet", a phone to "always landscape" (held upright with a 16:9 picture, the image shrinks
  to a third of the screen height, which is worse than turning the phone sideways). In portrait the host
  builds the virtual screen tall as well (2136x3200 for example), so the desktop gains a **tall screen** --
  it is not a landscape picture rotated by 90 degrees. The picture is shown whole, with bars, because
  scaling it to cover would leave only a vertical strip. The host cannot follow a rotation while streaming: it only logs a hint to press Stop and then Start, which
  re-mounts the screen in the new direction (about 3 s); a portrait size the driver has never declared is added
  automatically with one driver restart, about 4-7 s (6.1 s measured).
* **Button size**: small / medium / large / extra large, medium by default. It was never hard to open
  because it was too small -- the code measured the distance from the finger to the centre of the button,
  so a finger landing near the edge plus a pixel of jitter counted as a drag. It now measures how far the
  finger has moved from where it went down. Next to it there is "put the button back in the top right".
* **Exit 5 seconds after the link drops or streaming stops** (since 3.3.0, on by default): 5 seconds after the
  PC stops streaming or the link drops, the phone app exits back to the home screen instead of staying open;
  turn it off to stay in the app. It never triggers if the phone has not connected successfully (so opening
  the app before the first connection does not close it).

### The virtual display disappears after you stop

When you press `停止` (Stop) — or close the window and choose Quit (minimising to the tray keeps both the stream
and the screen as they are) — the program **removes the virtual display from the desktop**:
the display is gone from Windows display settings, and the desktop width goes back from 4480 to 2560.

> This was the most annoying thing about the early versions — the old code only "restored the virtual display to
> its original resolution", so the screen stayed attached to the system forever.
> It now goes through `SetDisplayConfig(SDC_USE_SUPPLIED_DISPLAY_CONFIG)`, which removes only that one virtual
> display's path and **never touches your real external monitors**. It takes 0.3-0.7 s and does not touch the
> driver either, so the next `开始投屏` (Start casting) needs no device enable (about 3 seconds to a picture since
> 1.8.0). Only quitting the program follows the "on exit" setting, and that part happens in the background after
> the window has already disappeared.

### Where settings and logs live

The two files always sit in **the same directory**:

* `settings.json` — the resolution / frame rate / bitrate / mode / screen position / window size you configured
* `DroidExtend.log` — the run log (the same lines you see in the UI log pane also land in this file; it rolls over
  to `.1` once it passes 2 MB). Since 3.1.0 it is compact like 2.x by default: only the lines users care about, local
  timestamps, no `[INFO]`/`[DEBUG]` level tags, and `[native]` diagnostics and mouse-drawing detail hidden; for every
  diagnostic tick 「完整日志（包含诊断和鼠标绘制细节）」 (verbose log) under `≡ → Settings → Startup and exit → 日志`
  (the `logVerbose` key in `settings.json`)

By default that is **the program's own directory** — if you used the installer, it's the directory you chose during
installation.
`≡ → Settings → About → 「目录」` has two buttons, 「打开程序目录」 (open the program folder) and
「打开配置目录」 (open the config folder), both opening Explorer straight there. The log pane's top-right
corner also carries 「复制」 (copy), 「另存」 (save as), 「清空」 (clear) and 「展开」 (expand -- it then covers
the whole window). The About page in settings always shows which directory is in use.

> If the program directory is not writable (for example if you installed into `Program Files`), it automatically
> falls back to `%LOCALAPPDATA%\DroidExtend`, recording the choice in `data_dir.txt` inside that directory.
> Settings from before 1.4.0 lived in `%USERPROFILE%\.droidextend\settings.json` and are migrated automatically on
> first launch.

---

## 3. Performance and tuning (measured)

Measured on this machine (RTX 5070 Laptop + Redmi 24091RPADC, Android 16, 1920×1080@60):

```
capture ddagrab (the 1.5-1.9 path) → h264_nvenc (GPU encode) → adb reverse → phone MediaCodec hardware decode
server: sent 1482 frames  dropped 0  bytes 7,614,539
phone:  Qin 304  Render 303  Drop 0  Avg 16ms/frame     ← every frame was rendered
```

**The bottleneck is the cable, not the software.** Use `测一下数据线速度` (Test the USB cable speed) to measure it
(about 6 seconds; ideally stop the stream first — the probe and the video compete for the same cable, and measuring
while streaming warns that the result is lower). It needs `toybox nc` on the phone, suggests a safe bitrate cap (75%
of the measured Mbps) and lowers a higher current cap automatically; you can also swap cables to compare, or read the
Mbps on the phone status overlay:

* On the same phone, swapping cables/ports makes a huge difference; three stages measured on this machine:
  * A charge-only cable → negotiated **USB 1.1 full speed, measured 13.7 Mbps**, and 1080p60 gets very blurry;
  * Swapping to a proper data cable → **measured 154.2 / 147.3 Mbps**;
  * Moving to a fast port → **measured 597 Mbps** (using incompressible random data; the phone itself reported
    receiving 56.0 MB in 0.79s).
    71 MB/s already exceeds USB 2.0's theoretical 60 MB/s ceiling, which means this cable is USB 3 class.
* How trustworthy the measurement is: the program makes **the phone report the actual number of bytes it received**
  and computes the rate as "total bytes ÷ total elapsed time (sending + draining)", so buffers can't fool it.
  By contrast, `adb push` numbers **cannot** be used as link speed (an all-zero file gets compressed — it once
  reported 1265 MB/s); `adb exec-out dd` only manages around 13 MB/s too, and that's the shell protocol's own
  ceiling.
* The default bitrate cap of **40 Mbps** is set for a decent everyday cable. It's a VBR ceiling, not a constant —
  a static desktop runs at only 1~2 Mbps, and only full-screen motion eats into that budget.
* With a fast enough link you can raise the cap to 80~120 Mbps directly; measured full-screen motion at 1080p60 with
  `画质 Q=20` (quality Q=20) only cost 2.3~2.7 Mbps (the content is just too simple), so **quality is mostly
  determined by Q — the bitrate cap is only a fuse**.
* If you're still on a slow cable, the program clamps the cap to a safe value after the speed test; you can also
  drop it to 8~10 Mbps manually.

Other tuning tips:

* **Prefer `h264_nvenc`**: ddagrab's D3D11 hardware frames feed straight into the encoder, so CPU usage is close to 0.
* **Screen tearing / dropped frames**: drop the frame rate to 30, or set the bitrate cap to 60% of the measured link
  speed.
* **Phone getting hot**: resolution and frame rate are the main factors; a phone running 1080p60 for a long time
  gets warm, which is normal.
* **A moment of black on first start**: ddagrab's frame 0 for every stream is a pure black frame; the program
  already drops it before encoding.

### Latency (measured)

Since 1.8.4 the phone reports back every 2 seconds how many frames it received, how many it showed and the
latency, and the host log writes a line only when the numbers really move (since 1.8.6: a frame rate that
changes by 25 %, a latency that changes by 50 ms, at least 10 seconds apart), such as
`采集 120 fps · 发送 19.8 Mbps · 手机 收 121 fps / 显示 122 fps · 20 ms`. The phone computes that number itself, and since 1.9.3 it means "host put the frame on the wire -> it is really on the screen" (it used to stop at "the phone received it", which is why it looked so much smaller). That single line tells you whether
the host never sent, the phone never received, or the phone decoded but never presented. The phone also prints its
own line every 10 seconds (since 1.8.6; straight away when frames start being dropped):
`perf fps=… latency_avg_ms=… latency_max_ms=… net_ms=… dec_ms=…`
(`adb logcat -s DroidExtend:I`). The timestamp is stamped by the host when it grabs the frame, and the phone
converts it using the clock offset established during the handshake.  Since 1.9.3 what is measured is the
**full path from the host putting the frame on the wire to it being on the glass**, split in two: `net_ms`
is "host sent it" to "the phone has it", `dec_ms` is "the phone has it" to "on the glass".  Measured here:

```
2.1.1 latency_p50_ms 15      latency_p90_ms 18~20  latency_max 45~55  net_ms 0~2  dec_ms 11~18
2.0.0 latency_p50_ms 13      latency_p90_ms 23~37  latency_max 43~56  net_ms 0~2  dec_ms 12~16
2.1.0 latency_p50_ms 13~15   latency_p90_ms 17~19  latency_max 46~55  net_ms 0~2  dec_ms 10~16
1.9.3  latency_avg_ms 17~31   latency_max 44~61   net_ms 0~12   dec_ms 14~26
1.5.x  latency_avg_ms  5~11   latency_max 26~45   (old definition: only "the phone received it")
```

Where the difference came from: `capture.py` used `p.stdout.read(65536)` to pull ffmpeg's output. Python's
`BufferedReader` keeps reading until 64 KB are filled before returning, and in practice it **handed over 64 KB only
once every 200.0 ms on average** (after switching to `os.read` it hands over 4.6 KB every 13.7 ms) — in other
words, the picture sat idly in the buffer for roughly 100 ms before entering the encoding queue, and on the phone
side it showed up as "accumulate a batch, then render it all at once" (the `Render time interval reaches 154~258ms`
in logcat is exactly that).
It now uses `os.read(p.stdout.fileno(), 65536)`, which takes data the moment it's available.
(The 2.x host was written in Python; since 3.0.0 the host is Rust and the capture chain in `dx-media` follows the
same behaviour — the old `host/capture.py` was removed in Stage 10.)

### Diagnosing stutter, and why GPU usage looks high

**First work out which stage is struggling.** Turn on the status overlay on the phone; it shows
`fps` and `latency` live:

* `fps` low, `latency` normal → the **USB cable** is out of bandwidth. Run "Measure the cable speed"
  on the PC; below 40 Mbps, replace the cable (on the same phone we measured a 40× spread:
  13.7 Mbps ↔ 597 Mbps).
* `fps` normal, `latency` high (since 2.1.1 normal is p50 15 ms / p90 18-20 ms; a number that **keeps climbing over one session** instead of hovering is decoder input queue backlog, which 2.1.1 fixed -- if you still see it, send the logcat; sustained > 60 ms counts as high) → the encoder or decoder is queueing. Pick a
  lighter encoder (`h264_nvenc` is the fastest on our machine), or drop to 30 fps.
* Both numbers fine but the image still stutters → the phone is thermal-throttling; see "Phone side".
* Even the PC's own mouse starts to lag → the GPU is saturated by something else; see below.
* On a two-GPU machine (e.g. NVIDIA + AMD integrated) capture fps stays low, or the capture GPU in the log is not the card you expected → pick it by hand under `≡ → Settings → Device → 采集显卡` (since 3.3.0). "Auto" prefers the native capturer (NVIDIA NVENC) when available, otherwise uses ddagrab and tries to pick the card the virtual screen sits on; the choice takes effect on the next stream start, and the grey detail line shows the capture GPU actually in use.
* With touch control off, tapping the phone picture stalls the video for about 1 second (a `behind` line in the log) → fixed in 3.3.0: turning off 「手机触摸控制电脑」 removes the `tcp:27184` reverse mapping, so the phone side no longer reconnects in a loop and holds up USB; if you still see it, make sure the program is 3.3.0 and touch really is off.

**High GPU usage is expected, and it follows directly from the virtual screen.** The virtual screen
is not a real panel, but the Windows desktop compositor (DWM) dutifully composites it like one —
the more pixels and the higher the refresh rate, the more it has to composite every frame. On top of
that, `ddagrab` (desktop duplication) pulls frames out of the GPU and the encoder reads them back
from it again. All of that lands on the graphics card, so a few percent to a low-teens percent of
steady GPU usage in Task Manager is by design, not a bug.
**Because of the virtual screen, GPU usage may be higher than you are used to.**

* To bring it down: **drop the resolution first, then the refresh rate** — the two multiply.
* Once the GPU really is saturated the virtual screen will start dropping frames. A different encoder
  will not help then; only fewer pixels will.
* `h264_nvenc` / `hevc_nvenc` / `av1_nvenc` use the dedicated encoder block on the card (NVENC) and do
  not compete with 3D rendering for compute. If you are worried about gaming, choose these three and
  not `libx264` (that one is pure CPU encoding).
* For what it's worth, the virtual screen's refresh rate does not have to match the primary display's.
  A 300 Hz primary with a 60 Hz virtual screen is fine, and cheaper.
* Do not move the virtual screen with third-party display tools. This program remembers the position
  itself, and an outside change is simply overwritten on the next launch.

**Phone side**: if the phone starts dropping frames as soon as it gets warm, the system is almost
certainly throttling. Charging over the cable makes it warmer, faster. You can:

* drop to 30 fps (in most content you will not see the difference);
* drop the resolution to 720p;
* exempt this app from battery optimisation in the phone's own settings (the app's settings panel has
  a button that jumps straight there).

**On "I changed the resolution and nothing happened"**: changing resolution / refresh rate / position
now applies **immediately** to a running virtual screen — no need to stop and restart. The program
retries up to four times and **judges success by the mode that actually took effect**, because Windows
briefly locks the display configuration while a mode change is in flight; the first attempt or two
failing is normal. If it never takes effect, check that "Follow the phone's resolution" is not ticked —
that option overrides your own choice.

**Why picking a size used to do nothing at all**: the virtual display driver does not accept arbitrary
sizes — it multiplies every `<resolution>` row in `vdd_settings.xml` by every refresh rate into one flat
mode table. A size outside that table comes back from `ChangeDisplaySettingsEx` as
`DISP_CHANGE_BADMODE` (-2) and the picture does not move. The old menu listed twenty-two hard-coded
sizes, eleven of which had no mode row behind them. The menu is now built from the driver's own table,
so a size it cannot produce is not offered; and if a request still misses, the log says the driver does
not have it — and the program no longer **waits nine seconds retrying, or restarts the picture for a
mode that never existed**. When the driver's table still has room, the missing size is written into
`vdd_settings.xml` and you are told to reinstall the driver (or reboot) to use it.

**Can the extra screen be treated as not existing when it is not in use?** Yes — that is the default.
"When not in use" has two modes. **Switch it off for real** (the default) disables the driver's device
node **when the program quits**, so the screen is not there at boot and remote-desktop tools such as
ToDesk or Sunlogin cannot enumerate it either; the program already runs as administrator, so this asks
for nothing extra. **Just take it off the desktop** leaves the driver alone and asks for nothing — the
screen still exists, it is simply not on the desktop. Both modes only affect **quitting**: an ordinary
`停止` (Stop) just takes the screen off the desktop without touching the driver, which is why starting
again takes about three seconds. Under `≡ → Settings → Device → Diagnosis and tools` there is also
"Shut the virtual screen down for real", if you want it gone right now. Note that writing `<count>` 0 into the driver
settings does **not** achieve this: MttVDD treats 0 as invalid (`Monitor Count is not valid`) and
creates one monitor anyway. If 「彻底关闭」 is selected and automatic casting / activating the virtual screen fails after a reboot (the 3.1.0–3.2.1 `pnputil`-only regression: `pnputil /enable-device` returns exit code 1167 on the disabled node, with the garbled / truncated "Microsoft PnP 工具" message), 3.2.2 fixes it: when `pnputil` fails the program falls back to a hidden-window PowerShell `Enable-PnpDevice`, so **no settings change is needed** — keep 「彻底关闭」 as it is.

**Where does everything live?** Mostly in the **install folder**: `settings.json`, `DroidExtend.log`,
downloaded updates (`updates\`), the update script and the short-lived elevation scripts (`tmp\`), and the cursor-check reports (`diagnostics\`, since 3.2.0).
Since 2.4.2 the window is rendered by WebView2, and **two things sit outside the folder on purpose**,
all of them recreated automatically: the start-up log `logs\boot.log` (in the data directory) and
`%TEMP%\DroidExtend-boot.log` (it exists to record what happened **before** anything in the folder was usable;
chosen by `dx-core`'s `paths.rs`: `logs/boot.log` in the data directory first, then `DroidExtend-boot.log` in
the temp directory), and the WebView2 profile/cache. The 2.4.9 and earlier Python host also wrote
`%LOCALAPPDATA%\DroidExtend\clr\` (the .NET / pywebview CLR loading directory; the Rust host no longer creates
it since 3.0.0). Uninstalling still means deleting one folder; delete those two if you want the machine spotless.

**What if the program is still in the tray when I uninstall?** Since 1.6.6 both install and uninstall
force-close `DroidExtend.exe` **and the adb daemon it started** (retrying up to eight times) before
touching files, and after the uninstall a detached script sweeps the folder once more. 1.6.5 and
earlier did not, so an uninstall could leave a few undeletable files behind (most typically the adb
files under the `tools` folder) -- delete them by hand after a reboot.

**Where does the window go when I click ×?** The first time, × asks: **hide to the tray** (the program
keeps running in the background and the stream stays up) or **quit**, with a
「不再提醒（记住这次的选择）」 (do not ask again, remember this choice) box next to them. After that it
stops asking. To change it back open **≡ → Settings → Start-up and quit → 「关闭窗口」** (what × does),
where "ask me every time" is always available. Hidden means the tray: left-click the tray icon and pick
「显示主窗口」 (show the main window), and since 2.4.4 starting `DroidExtend.exe` again just brings that
window back -- a second copy no longer starts. Since 3.2.1 this wake-up goes through the named event
`Local\DroidExtend.Activate`: even when the primary instance runs as administrator, a non-elevated second
instance started from the Start menu or desktop shortcut brings the tray window back to the foreground —
no UAC prompt, and UIPI no longer blocks it — and the tray icon itself is the **D** icon. The check box this replaced used to sit permanently in the
main window; it is gone in 1.6.8 -- where the window goes after × is not something a check box should
decide silently.

**Is the fps on the overlay my phone's refresh rate?** No. It is the **stream frame rate** (how many
frames the PC sent and the phone decoded). Since 1.6.8 it is followed by 「（屏 120 Hz）」 -- that one is
the panel's own refresh rate. 60 fps of video on a 120 Hz screen is normal.

---

## 4. Directory layout

```
droid-extend/
├─ DroidExtend.exe                ← the installed Rust GUI host (renamed from dist\dx-app-<version>.exe); normally you just double-click this
├─ 启动 DroidExtend.bat           ← launches the same program as DroidExtend.exe gui (no Python needed)
├─ 安装虚拟显示器驱动.bat         ← run once on first use (requires administrator)
├─ 构建手机端 APK.bat             ← only needed if you changed the phone-side Java code (UTF-8 no-BOM + `chcp 65001` wrapper that calls cargo xtask build apk)
├─ dist/
│   ├─ DroidExtend.apk           ← phone-side package (about 160 KB)
│   ├─ dx-app-<version>.exe      ← the Rust host (single portable executable; the installer stages it as DroidExtend.exe)
│   ├─ DroidExtend-Setup-<version>.exe ← Windows installer (about 28 MB)
│   └─ DroidExtend-Setup-2.4.9.exe ← the old Python-host installer (kept for rollback)
├─ rust/                          ← Windows side (Rust workspace, the default host since 3.0.0)
│   ├─ dx-app/                   CLI and GUI entry point (`gui`, `input`, `device`, `display`, `media`, `session` subcommands)
│   ├─ dx-shell/                 tao + wry window, tray, single instance, Bridge; web/ holds the embedded UI assets (app.js · index.html · style.css)
│   ├─ dx-session/               one casting session: display → capture → encode → USB → phone, plus touch service orchestration
│   ├─ dx-media/                 capture and encode orchestration (DroidCapture.exe / ffmpeg child processes, queue, frame dropping and recovery)
│   ├─ dx-input/                 touch injection service (authentication, gestures, SendInput, desktop coordinate mapping)
│   ├─ dx-display/               display control, virtual display driver lifecycle and repair
│   ├─ dx-device/                ADB management, APK install / version checks, USB link diagnostics
│   ├─ dx-protocol/              protocol frames, touch records and clock helpers
│   ├─ dx-update/                GitHub Release queries, update package verification, download and hidden install (complete since 3.2.0)
│   ├─ dx-core/                  shared configuration, paths, logging and version constants
│   └─ xtask/                    workspace automation (check, verify-version, hash, build apk|exe|installer|all, set-version, bump, release, auto-release)
├─ android/                       ← phone side (pure Java, no Gradle)
│   ├─ src/com/droidextend/MainActivity.java
│   ├─ src/com/droidextend/StreamClient.java
│   ├─ src/com/droidextend/VideoDecoder.java
│   ├─ src/com/droidextend/InputClient.java
│   ├─ src/com/droidextend/InputQueue.java   touch event queue (since 2.4.6: drags keep only the newest position)
│   ├─ src/com/droidextend/HudView.java      status overlay + draggable settings button (all hand-drawn)
│   ├─ src/com/droidextend/Stats.java        per-frame statistics
│   ├─ src/com/droidextend/AppLog.java       logging switch and file output
│   ├─ src/com/droidextend/Prefs.java        toggles, button size and position, screen direction
│   ├─ AndroidManifest.xml
│   └─ test/                     three JVM unit tests (InputQueue / TouchAuth / TouchMath)
├─ tools/                         ← bundled toolchain, driver scripts and installer scripts
│   ├─ installer/DroidExtend.iss ← Inno Setup script for the installer
│   ├─ platform-tools/adb.exe
│   ├─ ffmpeg/bin/ffmpeg.exe
│   ├─ native/DroidCapture.exe    ← the default capture helper since 2.0.0 (source in the same folder)
│   ├─ sdk/                      Android build-tools 34.0.0 + platform 34
│   ├─ vdd/                      Virtual Display Driver driver files + nefcon
│   └─ vdd_install.ps1           driver install script (administrator)
├─ assets/                        ← the intro artwork (one per language: SVG source + PNG exports)
├─ README.md                      ← the Chinese README
├─ README.en.md                   ← this file (English)
├─ 开发日志.md                    ← the development log (Chinese)
├─ CHANGELOG.en.md                ← the English version of the above
├─ AGENTS.md                      ← notes for the next person or AI touching this repo
├─ 第三方组件许可.txt             ← the licence notice shipped with the installer
├─ DroidExtend-光标诊断.zip       ← small helper users run when the cursor looks wrong (standalone)
└─ tests/                        ← fixtures only (protocol vectors and the 2.4.9 settings sample, used by Rust tests; the Python tests were removed in Stage 11, Rust tests live under rust/ and run with cargo test)
```

---

## 5. How it works

```
┌──────────── Windows host ──────────────┐         ┌──── Android ────┐
│ virtual display driver (IDD)           │         │                 │
│       ↓ desktop duplication (native)   │         │  SurfaceView    │
│   DroidCapture / ffmpeg + NVENC        │         │       ↑         │
│       ↓ access units (Annex-B)         │  USB    │  MediaCodec     │
│   TCP 127.0.0.1:27183 ─────────────────┼────────→│  hardware decode│
│   TCP 127.0.0.1:27184 ←────────────────┼─────────│  touch events   │
└────────────────────────────────────────┘ adb     └─────────────────┘
                                      reverse
```

(2.x implemented this in `host/*.py`; since 3.0.0 the same responsibilities are split across the Rust crates under `rust/`, and the steps below describe the current implementation.)

1. **`dx-display`** uses the Windows CCD API to activate the virtual display and place it next to the primary
   screen, then sets it to the resolution/refresh rate you picked with `ChangeDisplaySettingsEx`; on stop it uses
   `SetDisplayConfig(SDC_USE_SUPPLIED_DISPLAY_CONFIG)` to remove only that one virtual display path.
2. **`dx-media`** grabs that rectangle with the bundled `tools\native\DroidCapture.exe` by default: the desktop
   duplication texture is converted to NV12 by a video processor and goes straight into NVENC, zero copies end to end,
   and ffmpeg is not involved at all (that is the default path since 2.0.0). Without an NVIDIA card or H.264 it falls
   back to ffmpeg's ddagrab — also zero-copy into NVENC, also probing the `output_idx` to display mapping at startup
   and dropping the leading black frame.
   It reads ffmpeg's output with `os.read()` instead of `read()`, so the 64 KB buffer doesn't push latency up to
   ~100 ms (a 2.x lesson; the Rust capture chain lives in `dx-media`).
   ddagrab only knows DXGI **output indices** (not device names, and it has no desktop-coordinate option), while
   resolution **is not an identity**: `1920x1080` is both the most common laptop panel in the world and the virtual
   display's default. So when several outputs share the same size, the program uses gdigrab to capture the desktop
   rectangle the virtual display occupies and compares it pixel by pixel against a thumbnail of each candidate
   output — only the real one matches. **If it can't tell them apart it falls back to grabbing with gdigrab by
   desktop offset (slower, but always correct) — it never guesses output 0**, because guessing wrong means pushing
   your laptop's own screen to the phone. Since 3.3.0 `≡ → Settings → Device → 采集显卡` can pick the capture card (`capture_gpu` setting, empty = auto): a chosen card filters the native / ddagrab outputs by adapter instead of falling back to gdigrab when two cards have outputs of the same size; if the chosen card has no usable output the program reports an error telling you to pick another card instead of silently switching cards.
3. The encoded raw H.264 is split into access units and sent to the phone through the tunnel established by
   **`adb reverse tcp:27183`** (**`dx-session`** sets up the tunnel and **`dx-protocol`** splits the frames; the phone
   connects to its own `127.0.0.1:27183`, so it **runs entirely over USB with no Wi-Fi needed**).
   Every frame carries a host timestamp, from which the phone computes and displays the end-to-end latency.
4. On the phone, **`VideoDecoder.java`** pulls the SPS/PPS out of the stream itself to configure MediaCodec, and
   renders the hardware-decoded output straight to a `SurfaceView`.  Since 1.9.3 it no longer "jumps to the next
   keyframe when the backlog grows": dropping a P frame smears everything after it.  A phone that reads slowly now
   pushes back through the TCP window to the host, where the capture side drops frames before they are encoded.
5. Touch events travel back over **`tcp:27184`**: the phone normalizes coordinates against the image's aspect
   ratio → the host's **`dx-input`** injects them with `SendInput` in absolute coordinates across the whole virtual
   desktop, as a real mouse. The server authenticates touch first (`AUTH=7` challenge / response, mode `compat` /
   `strict` / `off`, `compat` by default), then runs the 9-byte touch records and the gesture state machine
   (tap / double click / drag / half-second hold = right click / two-finger scroll).
   Since 3.3.0 this tunnel **only exists while 「手机触摸控制电脑」 (phone touch controls the PC) is ticked**: turning
touch off removes the `tcp:27184` reverse mapping and turning it on rebuilds it, so tapping the phone while touch is
off no longer makes `InputClient` reconnect in a loop and hold up USB, and the video no longer stalls for about a second.

---

## 6. FAQ

**Q: I have **v1.4.0 or earlier** installed and clicking "Install / repair" (the driver button) does nothing?**
A: That's a fixed bug ([issue #1](https://github.com/Blank2007/DroidExtend/issues/1), thanks to
[@Bai-2008](https://github.com/Bai-2008) for reporting it): in v1.1.0–v1.4.0 the driver install script had the
developer machine's path hard-coded, so it failed for every user, and the failure message was swallowed by the
elevated child process, leaving the UI showing nothing at all.
**Upgrade to v1.4.1 and you're done.** To verify: after installing the driver you should see `MttVDD` in
"Device Manager → Display adapters"; and `source missing` should no longer appear in the log file
(`≡ → Settings → About → Open the config folder`).
As a manual fallback, right-click `安装虚拟显示器驱动.bat` → "Run as administrator"; it drives the very same
script as the button.

**Q: The driver is installed and `MttVDD` is right there in Device Manager, but the moment I click "Start casting"
it says "虚拟显示器无法激活（未上桌面）" (the virtual display can't be activated / not on the desktop)?**
A: That's a bug in **v1.5.0 and earlier**, and it's fixed. The cause was that the
**`vdd_settings.xml` shipped with the driver listed too many mode combinations**: the driver multiplies "each
resolution × each refresh rate" into one flat table and hands it to Windows, and that table has a fixed-size
buffer; ours had 22 × 5 = 110 combinations, and past the limit `IddCxMonitorArrival` gets rejected by the system
(`STATUS_NOT_SUPPORTED`), so the adapter comes up and the monitor object is created, **but there is simply no such
display on the desktop** — which makes any call to set a resolution or attach a display fail by construction.

**Upgrade to v1.5.1 and you're done.** That release compresses the mode table to 11 × 5 = 55 combinations, adds a
hard cap to `add_resolution`, and the install script now resets the table automatically when it finds one that's
too large. On a machine that's already affected, clicking
**"Install / repair"** once fixes it (effective after the device restarts).
To check for yourself: restart the program and the driver-ready line in the log shows the mode count
(on 2.4.9 and on 3.2.0 and later you can also press "Check for updates" under ≡ → Settings → About to trigger a refresh).

**Q: Are there other reasons for "虚拟显示器无法激活（未上桌面）" (the virtual display can't be activated, not on the desktop)?  (Since 1.9.2 the program tries again by itself.)**
A: Yes, and they have nothing to do with whether the driver is installed or how big the mode table is.  For a screen that is **not on the desktop**, Windows can only read "the mode you had last time" out of the registry, while the driver's mode table does move (`add_resolution` drops its own lines when the table is full, a re-install overwrites the whole thing).  When the two disagree, `ChangeDisplaySettingsEx` keeps failing with -1 and then -2 and the screen never arrives.  On top of that, `\\.\DISPLAYnn` is not an identity -- one Extend or one driver restart changes it (167 → 172 was measured here), so pinning that name means attaching a screen that no longer exists.

**Since 1.9.2** the program will: (1) pick the closest mode from the table the driver reports **right now** and attach with it; (2) re-resolve the display number every round (the log line "显示号变了：..."); (3) after six failed rounds **restart the driver device node once** and try three more rounds (log lines "重启虚拟屏的设备节点再试" / "重启驱动之后它上桌面了"); (4) if it still fails, print one "诊断：..." line with the driver state, whether the node is on, the adapter, the display count, the usable mode count and the desktop path count.  If it genuinely will not come up, send that "诊断：" line plus ten lines around it in an issue -- that is enough.

**Q: Clicking "安装 / 修复驱动" (Install / repair) fails or does nothing?**
A: **Since 3.1.0 driver toggles no longer go through PowerShell**; they call the system's own `pnputil` directly (hidden, no window). Only installing / uninstalling the driver still runs the bundled `tools\vdd_install.ps1` / `tools\vdd_uninstall.ps1` hidden in the background.
If Windows PowerShell cannot start on this machine (common on stripped Windows images such as "纯净版" or LTSC; the script never ran, which is why the log is empty), open an elevated command prompt and run `tools\vdd_install_cmd.bat` -- **a completely PowerShell-free install path** that uses Windows' own `certutil` plus the bundled `nefcon` (the signer certificate ships as `tools\vdd_signer.cer`).
The startup log no longer prints a `PowerShell:` line; when started non-elevated via `--no-elevate` / `DX_NO_ELEVATE`, operations that need administrator rights report "没有管理员权限" (no administrator rights) directly.


**Q: How do I upgrade to a new version?**
A: In-app updates work since 3.2.0. To check manually, open `≡ → Settings → About` and press "Check for updates" (tick 「测试版也算上」 (include pre-releases) first if you want beta builds too). When a new version is found, a dialog lists the release notes and offers "Open download page" and "Download and install" — "Download and install" saves the installer under `updates\` in the data directory and verifies it: the download URL must be official GitHub HTTPS, the release must publish a SHA256, the byte count must match, the SHA256 must match, and the file must start with `MZ` and be a PE file; **if any check fails it does not install**. Once verified, a hidden `apply_update.ps1` waits for the current process to exit (up to 180 seconds), runs `/SILENT /NORESTART /DIR=<install dir>`, restarts the new version, deletes the installer and script, and leaves `apply_update.log` in the update directory — no window appears at any point.
Automatic check: about 3 seconds after start-up, when "启动时自动检查新版本" (check automatically at start-up) is on (default on, after the terms are accepted), the program checks once following the 「测试版也算上」 setting; a new version raises a tray notification and, while not streaming and if that version has not been announced yet, one dialog (once per version).
The updater's proxy order is environment variables > IE system proxy > direct; the IE system proxy does not support PAC — set `HTTP_PROXY` / `HTTPS_PROXY` if you need a proxy.
**Note: 3.0.2 / 3.1.0 do not contain this updater.** If you are on one of those, download `DroidExtend-Setup-3.3.0.exe` from [Releases](https://github.com/Blank2007/DroidExtend/releases) and install it once; in-app updates work from then on (3.2.0 and later update in-app, so 3.2.0 → 3.2.1 → 3.2.2 → 3.3.0 goes through the updater). 2.4.9 keeps its original in-app "Check for updates" (it only offers a download link), so moving to the Rust version still means installing a current installer by hand. A beta exists to try new things out and can be rough; stay off it if you do not want that.

**Q: The updater says "this program has no code signing certificate" — is that unsafe?**
A: That's the truth, and it needs saying plainly: this project has not bought (and does not intend to buy) a code
signing certificate, so Windows will not stamp the installer as "signed", and the program **will not pretend**
otherwise — the update confirmation dialog says so outright.
Actual integrity rests on **checksums**: the SHA256 comes from both the GitHub API's `digest` field and the checksum
table in the release body, and both must agree before anything is installed. That stops tampered downloads,
man-in-the-middle package swaps, and proxies returning truncated files — but it does not stop a premise-level attack
in which "the GitHub repository itself is controlled by someone else".
If that bothers you, download manually from the [Releases](https://github.com/Blank2007/DroidExtend/releases) page
and check the SHA256 yourself. 3.2.0 makes in-app updates available and 3.2.1 keeps them, but there is still no code signing and no install result receipt (`apply_update.log` stays in the update directory); when installing by hand, verify the checksum table on the release page.

**Q: The phone only shows a wallpaper and a taskbar, looking exactly like the main screen?**
A: That is precisely what a **successful extension** looks like — a newly attached display defaults to the same
wallpaper, and Windows draws another taskbar on it, so an empty extended display looks identical to the primary at
a glance. Your windows are on the **primary** screen, so of course the phone doesn't show them: drag any window
toward the extended display (to the right of the primary by default) and that window appears on the phone
immediately. The log line
`拓展屏就绪: \\.\DISPLAY20 -> 1920x1080@60 at (2560,0)` (extended display ready …) is its desktop coordinate, and
`投屏已开始: extend …` (casting started: extend …) means this is the display being streamed.

**Q: The phone is black / only shows status text?**
A: The phone locked its screen. Press the power button to wake it and unlock it; the app reconnects automatically
(retrying every 700 ms).

**Q: It keeps saying "等待手机连接…" (waiting for phone to connect)?**
A: Run `adb devices` and look for `unauthorized` — that means nobody tapped Allow on the phone. The status
line refreshes the device list by itself every four seconds, so plugging the cable back in needs no button.

**Q: I clicked start casting but the desktop didn't change?**
A: Look for the `ChangeDisplaySettingsEx -> SUCCESSFUL` line in the log.
If it says `FAILED`, the resolution usually isn't in the driver's mode table; the program automatically picks the
nearest available mode and records that in the log.

**Q: The desktop layout is a mess after stopping?**
A: Normally `停止` (Stop) removes the virtual display from the system and the desktop width shrinks back on its own.
If the process gets **force-killed** partway through (ended from Task Manager, or the cable is yanked), the virtual
display may stay in the system — just run `DroidExtend.exe` again and click `开始投屏` (Start casting) followed by
`停止` (Stop) to clean it up; you can also set it to "Disconnect this display" in Display settings.

**Q: Touch doesn't respond?**
A: First check whether the phone app's status bar shows a latency number (that means the tunnel is up). Touch runs
over `tcp:27184`, and `adb reverse` stops working after you replug the cable; press `停止` (Stop) and then
`开始投屏` (Start casting) to rebuild the tunnel (since 3.3.0 only the video tunnel is created while touch is off, and
`tcp:27184` is added when touch is turned on). Since 3.3.0 taps made while touch is off do not take effect and are not
replayed after touch is turned back on.
Since 3.0.0 touch is served by `dx-input`, whose authentication defaults to `compat` (the old 2.4.9 phone APK still
works); `strict` accepts only clients with the challenge-response handshake — the old 2.4.9 APK would show no touch
response — and `off` disables authentication. Gestures are the same as 2.4.9.

**Q: The phone app closed itself after I stopped streaming on the PC?**
A: Since 3.3.0 the phone's display settings have an "Exit 5 seconds after the link drops or streaming stops" switch, on by default: 5 seconds after you press Stop on the PC or the link drops, the phone app exits back to the home screen. Turn the switch off to stay in the app; it never triggers if the phone has not connected successfully.

**Q: Why can't the NVIDIA Control Panel (or AMD software) see the virtual display?**
A: That is a platform limitation, not a broken install. The NVIDIA / AMD control panels only enumerate displays connected to a GPU's **physical output ports** (HDMI / DisplayPort) that completed the I2C / EDID handshake; the virtual screen is a Windows IddCx software virtual display driver (MttVDD) with no physical port and no EDID, so it never shows up in the NVIDIA Control Panel (likewise G-SYNC, RTX HDR, RTX Video, digital vibrance and DSR only apply to physical screens). Set the virtual screen's resolution / refresh rate under the program's Picture page (or Windows Display settings); if you really need it visible and controllable in the NVIDIA Control Panel, the only way is an EDID emulator plugged into a physical GPU output.

**Q: The metrics on the main window stay at `-` / how do I change the capture GPU?**
A: Since 3.3.0 the four metrics (capture fps, send Mbps, phone fps, display ms) and the capture-GPU readout refresh live with the session; they show `-` when nothing is streaming. If they stay `-` while streaming, first check the exe is 3.3.0 or newer. To change the capture card: `≡ → Settings → Device → 采集显卡`, pick `自动（推荐）` (Auto) or a specific card; it takes effect on the next stream start (the log writes `采集显卡: …`). Picking the AMD integrated GPU with AMF encoding also captures through ddagrab (fixed in 3.3.0; it used to fall back to gdigrab or show no picture).

**Q: Do I need to rebuild anything if I switch phones?**
A: No. The protocol and the resolution are both negotiated at runtime, and any Android 5.0+ arm64/arm phone can
install it.

### Huawei / HarmonyOS devices

Huawei devices need three extra things done first, or you will most likely get "no device detected" or
"clicked start casting and nothing happened": enable **「仅充电时允许 ADB 调试」** (Allow ADB debugging when
charging only) in Developer options and set the USB preference to "File transfer" (do not leave it on
"Charge only"); if DevEco Studio or Huawei PC Manager is installed, **hdc steals the device** (adb and hdc
both use port 8710) — end `hdc.exe`, quit both programs, then replug; if the phone-side app will not install,
HarmonyOS **Pure mode** is blocking it — turn it off under `设置 → 系统和更新 → 纯净模式` (Settings → System &
updates → Pure mode). The symptom-by-symptom table, the known limitations (HarmonyOS 4.x is still an
AOSP-compatible layer and works; pure HarmonyOS NEXT / 6.0 does not), and what to put in an issue are in
**[docs/HUAWEI.en.md](docs/HUAWEI.en.md)**.

---

## 7. Rebuilding the APK / exe / installer (optional)

Building and releasing moved entirely into the Rust `xtask` (since Stage 11; no Python needed). From the repository root (`cargo xtask` is an alias defined in `rust/.cargo/config.toml`; the long form is `cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- <subcommand>`):

```powershell
cargo xtask build apk             # output dist\DroidExtend.apk
cargo xtask build exe             # output dist\dx-app-<version>.exe
cargo xtask build installer       # output dist\DroidExtend-Setup-<version>.exe (needs Inno Setup 6's ISCC)
cargo xtask build all
# any build subcommand accepts --dry-run (print the plan) or --json (machine-readable output)
```

* `build apk`: implemented natively in `rust/xtask/src/build.rs`: aapt2 → javac → D8 → miniz_oxide packaging (fixed dex timestamp 1980-01-01) → zipalign → apksigner sign and verify, using the bundled `tools/sdk` and JDK. You can also double-click `构建手机端 APK.bat` (a UTF-8 no-BOM + `chcp 65001` wrapper that calls `cargo xtask build apk`). No Android Studio and no Gradle required.
* `build exe`: `cargo build -p dx-app --release --offline`, copying `rust\target\release\dx-app.exe` to `dist\dx-app-<version>.exe`.
* `build installer`: calls Inno Setup 6's ISCC (`DX_ISCC` → `%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe` → Program Files → PATH); the script is `tools/installer/DroidExtend.iss`.

A few easy traps:

* Resources must first be compiled into a `res.zip` with **`aapt2 compile --dir android\res`**, and that zip is then
  passed to `aapt2 link` as a positional argument; you also have to give `link` **`--java <dir>`** for `R.java` to be
  generated — without it, any code using `R.color.xxx` fails to compile with `找不到符号 R` (cannot find symbol R).
  The generated `R.java` must be handed to javac as well.
* The version number lives only in `[workspace.package] version` in `rust/Cargo.toml`: `cargo xtask set-version <version>` or `cargo xtask bump <major|minor|patch>` updates the 24 version literals across 8 files (`Cargo.lock`, `AndroidManifest.xml`, the installer script, contract tests and so on; `cargo xtask verify-version` checks them; versionCode only increments when the version string changes). Do **not** also pass `--version-code/--version-name` on the command line, or you'll have a second source of truth, and sooner or later the two will disagree.
* The signing key is at `android/droidextend.keystore` (not inside `android/build/`, because `--clean` deletes that
  directory). Changing the key makes every subsequent install fail with `INSTALL_FAILED_UPDATE_INCOMPATIBLE`, so you
  have to uninstall first — though `install()` in `dx-device` (since 3.0.0; `host/adb.py` up to 2.4.9) already
  calls `uninstall()` and reinstalls automatically when it hits that error.

The icons (`android/res/mipmap-*` and `DroidExtend.ico`) are drawn, not sourced, and the outputs are committed
to the repository: the root `DroidExtend.ico` (all seven sizes) and the five `mipmap-*` densities on the phone
side, drawn the same way so the desktop and the phone show the same badge. The newer generator
`tools/make_icon.py` (which needed Pillow) was removed in Stage 10's Python clean-up and the older pre-2.4.3
`android/make_icon.py` (Android half only) was removed in Stage 11's Python clean-up; the outputs stay and changing the icons now means bringing your own tool.

The installer stages that exe as `DroidExtend.exe`; for the portable build run `dx-app-<version>.exe gui`
(renamed to `DroidExtend.exe` a plain double-click works too — the GUI is entered implicitly).
The HTML/CSS/JS interface lives in `rust\dx-shell\web\` and is embedded into the executable at compile time by
`dx-shell/src/assets.rs` via `include_str!` / `include_bytes!`, so there is no `--add-data`-style packaging step,
and neither PyInstaller nor `--onedir` is used any more.

---

## 8. Rebuilding the Windows installer and releasing

After installing [Inno Setup 6](https://jrsoftware.org/isdl.php) (or running
`winget install --id JRSoftware.InnoSetup`):

```powershell
cargo xtask build installer     # finds ISCC automatically (DX_ISCC → %LOCALAPPDATA% → Program Files → PATH)
# or call ISCC directly:
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" ".\tools\installer\DroidExtend.iss"
```

The output overwrites `dist\DroidExtend-Setup-<version>.exe` directly (about half a minute, lzma2/max).

The script is at `tools/installer/DroidExtend.iss`; the key points:

* It packs only the files needed **at runtime**: `dist\dx-app-<version>.exe` (staged as `DroidExtend.exe`), `tools\ffmpeg`, `tools\native`,
  `tools\platform-tools`, `tools\vdd`, `tools\vdd_install.ps1`, `dist\DroidExtend.apk`.
  Since 3.0.0 there is no `_internal\` runtime folder any more.
  **`tools\sdk` (251 MB) and `tools\vdd\*.zip` are not packed** — they're only needed to rebuild the APK, and they
  are exactly what would blow the project up from 114 MB to 365 MB.
* The Start menu, desktop shortcuts and autostart all launch `DroidExtend.exe` with the `gui` subcommand; there is also a "repair: back to single screen" shortcut (`--fix-display`). Since 3.2.1 the desktop-shortcut task no longer uses `checkedonce` and `[Setup] UsePreviousTasks=no` prevents inheriting an old unticked state, so an upgrade ticks it by default and refreshes the desktop shortcut (with the `gui` argument); the installer's first page shows the `cn.SelectDirReuse` / `en.SelectDirReuse` note when it reuses the previous install directory, and `DroidExtend.exe` carries its own Win32 icon resources. An upgrade does not run the old uninstaller: the installer first ends a running `DroidExtend.exe`, sets `UninstallLogMode=overwrite` to discard the old 2.4.9 uninstall log and adds `[InstallDelete]` to remove the legacy `_internal` / `_runtime` directories (so uninstalling after an upgrade does not delete user data), backs up `settings.json` to the temp folder (defensive; restored afterwards if missing), and removes the old autostart entries (the scheduled task `DroidExtend` and the registry `HKCU\...\Run` value).
* Uninstalling keeps `settings.json`, logs and cache by default — including after an upgrade install; only running the uninstaller with `/DELETEUSERDATA` removes user data too. The virtual display driver is kept and has to be uninstalled separately from Device Manager.
* A first install goes to `{localappdata}\Programs\DroidExtend` (`DefaultDirName`); `UsePreviousAppDir=yes` makes an existing older version reuse the previous install location recorded in the uninstall registry ("Apps & features") — it is not a hard-coded path — and the first wizard page says so. `PrivilegesRequired=admin` — one UAC prompt at install time (see above). The program writes adb's temporary files under its own `tools\tmp` (plain rights cannot do that
  inside `Program Files`), touch injection has to get past UIPI, and switching the driver's device node on and
  off needs administrator too, so the installation itself already needs one elevation.
* The virtual display driver is a system-level component, so the installer **doesn't do it for you** — that is
  left to 「安装 / 修复驱动」 (Install / repair) under ≡ → Settings → Devices in the app.
* The Chinese UI starts from the English `Default.isl` and overrides the strings in `[Messages]`
  (the official `ChineseSimplified.isl` download source was unavailable at the time); the script file must be saved
  as **UTF-8 with BOM**, or Inno parses it as ANSI and all the Chinese turns to garbage.
* When editing the script, note that the `[Setup]` section uses `=`, while the parameters of the
  `[Files] / [Icons] / [Run] / [Tasks]` sections use **`:`** — writing `Comment="…"` fails compilation immediately
  (`Unrecognized parameter name`).

### Releasing (maintainers)

Stable release (no beta warning):

```powershell
cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- release 3.3.0 --notes dist\notes-3.3.0.release.md `
  --asset dist\dx-app-3.3.0.exe --asset dist\Stage17-AcceptanceReport-zh.md `
  --asset dist\Stage17-AcceptanceReport-en.md --asset dist\Stage17-Evidence-and-Release.zip `
  --branch rust-rewrite
```

Beta prerelease:

```powershell
cargo xtask auto-release 3.2.3 --notes dist\notes-3.2.3.release.md
```

* `release` only publishes; it does not rebuild. Run `cargo xtask build all` and inspect the products first. It handles version syncing (like `set-version`), `git add` / `commit` / annotated tag / push, the GitHub Release and asset uploads, and appends the checksum table (size and SHA256 of every asset) to the end of the body — unless the notes already contain a `## 校验` or `### 校验` heading. It supports `--dry-run`, `--prerelease`, `--bump`, `--message` and `--build`.
* `auto-release` runs fmt → clippy → build all products → `cargo test --workspace --all-targets` → `xtask check` → product verification, and then publishes the prerelease; the beta body starts with the three fixed lines `⚠️极度不建议更新该beta版` (after publishing it verifies prerelease, the three warning lines, the asset sizes and SHA256 in the body, and that `latest` does not point at a prerelease). `--dry-run` only prints the plan.
* Version commands: `cargo xtask set-version <version>`, `cargo xtask bump <major|minor|patch>`, `cargo xtask verify-version`, `cargo xtask check`, `cargo xtask hash <file> [--json]`, `cargo xtask build-info [--json] [path]`.
* When git is not on PATH, set `GIT_EXE=<path to git.exe>`; when a direct upload fails, set `DX_UPLOAD_PROXY=http://127.0.0.1:7897`. The token is read from `GITHUB_TOKEN`, then `%USERPROFILE%\.config\droidextend\github.token`, then `%LOCALAPPDATA%\DroidExtend\github.token`, and is never written to `.git/config`.
* Older products (such as 3.0.0) stay in `dist\`; do not overwrite or delete them — new versions use new filenames.

---

## 9. Credits, contact and license

### Third-party components

This project stands on other people's shoulders; the components below **were not written by me**, and I thank them
all:

| Component | Purpose | License | Source |
| --- | --- | --- | --- |
| **Virtual Display Driver (VDD)** | Makes Windows genuinely gain an extra virtual display — the foundation of "a real extended desktop" | MIT | [VirtualDrivers/Virtual-Display-Driver](https://github.com/VirtualDrivers/Virtual-Display-Driver) |
| **nefcon** | Silent install/uninstall of device drivers (instead of opening Device Manager by hand) | MIT | [nefarius/nefcon](https://github.com/nefarius/nefcon) |
| **FFmpeg** | `ddagrab` desktop duplication + `h264_nvenc` hardware encoding (invoked as a separate process; since 2.0.0 the fallback for the native helper) | GPL-3.0 | [ffmpeg.org](https://ffmpeg.org/) |
| **NVIDIA Video Codec SDK** | `nvEncodeAPI.h` headers and the zero-copy NVENC interface (`RegisterResource` / `MapInputResource`); the native capturer calls it directly since 2.0.0 | NVIDIA SDK License | [developer.nvidia.com/video-codec-sdk](https://developer.nvidia.com/video-codec-sdk) |
| **Android SDK Platform-Tools (adb)** | Installing the phone-side APK and establishing the two `adb reverse` tunnels | Apache-2.0 | [developer.android.com](https://developer.android.com/tools/releases/platform-tools) |
| **R8 / D8** | Compiles Java to dex only **when building** the APK (not distributed at runtime) | BSD-3-Clause | [r8.googlesource.com/r8](https://r8.googlesource.com/r8) |
| **Rust** | The program itself (the `dx-app`, `dx-shell`, `dx-session` and other crates under `rust/`) | MIT / Apache-2.0 (Rust standard library and toolchain) | [rust-lang.org](https://www.rust-lang.org/) |
| **tao / wry** | Native window and WebView2 bindings (`dx-shell`) | Apache-2.0 / MIT | [tao](https://github.com/tauri-apps/tao) · [wry](https://github.com/tauri-apps/wry) |
| **serde / serde_json / miniz_oxide** | Configuration and protocol serialization, ZIP extraction inside APKs | MIT / Apache-2.0 / Zlib | [crates.io](https://crates.io/) |
| **Microsoft Edge WebView2** | Renders the interface (since 2.4.2 the UI is HTML/CSS shown in the WebView2 that ships with Windows; since 3.0.0 through `wry` / `webview2-com`, with `WebView2LoaderStatic` linked statically into `DroidExtend.exe` and the Evergreen Runtime not redistributed) | Free redistributable component (Microsoft) | [learn.microsoft.com](https://learn.microsoft.com/microsoft-edge/webview2/) |
| **Inno Setup** | Generating the installer | Inno Setup License | [jrsoftware.org](https://jrsoftware.org/isinfo.php) |

The full license texts, copyright notices and exactly what is distributed for each component are written up in
**[`第三方组件许可.txt`](第三方组件许可.txt)** (Chinese; it ships inside the installer too, and you can open it from
`≡ → Settings → About → 第三方组件许可` in the app). Since 3.3.0 this project is released under the **MITNC-1.0 (MIT + NO CLAUDE)** licence — source-available, not OSI-approved open source, usable, modifiable and redistributable by everyone except Anthropic, PBC and its affiliates; the full text is in [LICENSE](LICENSE). Third-party components keep their own MIT / Apache-2.0 / BSD licences, and those licences require that "the notice be included
when distributing binaries", so that file travels with the installer — it isn't optional. The historical paragraphs for
old components (Python / Tcl-Tk / pywebview / pythonnet / PyInstaller) were cleaned up completely during the 3.0.0
wrap-up: the file is now 8 sections, 249 lines, 14,166 B (VDD, nefcon, FFmpeg, adb, R8/D8, WebView2, Inno Setup, unused; it was 249 lines, 14,074 B at the Stage 10 wrap-up, removing the `make_icon.py` mention in Stage 11 made it 247 lines, 13,916 B, and changing the project-licence paragraph to MITNC-1.0 in 3.3.0 made it 249 lines, 14,166 B), and those old component names no longer appear.

### Implementations we learned from

The 2.0.0 native capturer was not invented from nothing. The desktop duplication API hands you a cursor
shape, and how to put that shape back into the picture -- and how to lay out the whole capture-to-encode
pipeline -- came from following paths other people had already walked.

| Project | What it gave us |
| --- | --- |
| [Microsoft Learn · Desktop Duplication API](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nn-dxgi1_2-idxgioutputduplication) | The semantics of `AcquireNextFrame` / `GetFramePointerShape` / `PointerPosition`, including the rule that trips everybody: the cursor only comes back together with a desktop update |
| [DirectX-Graphics-Samples · DesktopDuplication](https://github.com/microsoft/DirectX-Graphics-Samples) | The smallest working DDA + D3D11 skeleton, and how to tell a `COLOR` shape from a `MONOCHROME` one |
| [OBS Studio · win-capture](https://github.com/obsproject/obs-studio/tree/master/plugins/win-capture) | The cursor is its own little image plus a position -- do not count on it being baked into the desktop frame; and take the cursor size from the actual resource, not from system metrics |
| [Sunshine](https://github.com/LizardByte/Sunshine) | Proves that staying in VRAM (duplication all the way to the encoder, never touching system memory) works; also that drawing the cursor with D3D is the normal approach -- we hand that step to a second video-processor input instead and save the extra draw |
| [FFmpeg · ddagrab](https://ffmpeg.org/ffmpeg-filters.html#ddagrab) | The capture path from 1.8.5 through 1.9.3, and the thing this release replaces; without it as a reference we would not have known where the time went |
| [NVIDIA Video Codec SDK samples](https://github.com/NVIDIA/video-codec-sdk) | The NVENC setup sequence (`NV_ENC_PRESET_CONFIG` -> `NV_ENC_INITIALIZE_PARAMS` -> `EncodePicture` -> `LockBitstream`) and what the `P1`-`P7` presets and the `ULTRA_LOW_LATENCY` tuning tier actually mean |

Not one line of code from those projects was copied into this repository; what we borrowed is the **approach**
and the **traps**.
This project's own code (the Rust in `rust/`, the Java in `android/src/`, the scripts in `tools/`, the icons and
the documentation) is released under the **MITNC-1.0 (MIT + NO CLAUDE)** licence (source-available, not OSI-approved open source; Anthropic, PBC and its affiliates are excluded from the grant); see [LICENSE](LICENSE).
The icons were originally generated pixel by pixel in code by `tools/make_icon.py` (Pillow): the root `DroidExtend.ico` with
all seven sizes, plus the five `mipmap-*` densities on the phone side. No off-the-shelf assets were used; the
letter D is drawn in Microsoft YaHei Bold on a grey gradient tile, and the Android adaptive icon splits it into
a gradient background layer plus a 46 % foreground layer so the phone shows the same badge as the desktop.
That script was removed in Stage 10 and the older pre-2.4.3 `android/make_icon.py` was removed in Stage 11; the generated outputs stay.

> ⚠️ **If you find your work used here without attribution, or an attribution/license written incorrectly, please
> contact me and I'll add it in the next release. If there's any infringement, contact me directly as well and I'll
> deal with it immediately.**

### Contact me

| | |
| --- | --- |
| 👤 **Author** | [@Blank2007](https://github.com/Blank2007) (Void_Blank) |
| 🐙 **GitHub** | Issues / suggestions / bug reports: [**Blank2007/DroidExtend/issues**](https://github.com/Blank2007/DroidExtend/issues) —— the fastest way to reach me |
| 💬 **GitHub Discussions** | You're also welcome to drop by the repository [home page](https://github.com/Blank2007/DroidExtend) and hit ⭐ or open a Discussion |
| 📧 **Email** | 1553008865@qq.com |
| 📧 **Backup email** | lsw1553008865@gmail.com |

### One last word

This software — from the very first line of Python to the Rust it is today, to the APK, from the icon to the installer, including this README —
was **written entirely by an AI coding agent (DeepSeek Harness / deepseek-flash) in a single session on 2026-10-10**.
The human ([@Blank2007](https://github.com/Blank2007)) supplied the requirements, set the direction, plugged in a real
device to test, and signed off. The whole process, every pitfall along the way and all the measurements are in
**[CHANGELOG.en.md](CHANGELOG.en.md)** (English) and **[开发日志.md](开发日志.md)** (the Chinese original).
