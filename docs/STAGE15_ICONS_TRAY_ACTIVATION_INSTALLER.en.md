> - Report date: 2026-12-20
> - Baseline: 3.2.0 (versionCode 80) → target version: 3.2.1 (versionCode 81; APP_DATE=2026-12-20)
> - Verdict: **conditional PASS (final gates and independent review completed)** — all three user-reported items (missing window/tray/file icons, questions about the installer directory with the desktop-shortcut refresh, and a shortcut failing to reopen the window after minimising to the tray) are implemented; on the final exe the icon-resource check, the non-elevated activation probe (ALL_OK) and the elevated activation probe 17/17 passed; final gates passed (fmt / clippy / tests / verify-version / EN all green; 39 suites / 1465 passed / 0 failed / 4 ignored), final-exe icon/tray probes re-checked (non-elevated activation probe ALL_OK; tray overflow popup first cell shows the D icon), full mirror e2e **163/163**, real-device installer upgrade 3.2.0→3.2.1 **17/17** (frozen Setup silently overwrote in 2.91 s), independent verifier conditional PASS (BLOCKER 0; open MAJOR 0); 3.2.1 was published on 2026-12-20 23:07:53 +08 (release id `490128562`, CI run `50641673379` success); release facts are in §5.2.
> - Chinese version: [阶段15-图标托盘激活与安装目录修复.md](阶段15-图标托盘激活与安装目录修复.md)
> - Verification report: [docs/evidence/stage15/verifier-report.md](evidence/stage15/verifier-report.md)
> - Evidence index: [docs/evidence/stage15/EVIDENCE-INDEX.md](evidence/stage15/EVIDENCE-INDEX.md); archive `dist/Stage15-Evidence-and-Release.zip` (hash and release facts in §5.2)
> - Note: release facts are in §5.2 (backfilled from post-release checks on 2026-12-20 23:18 +08); `dist/Stage15-AcceptanceReport-{zh,en}.md` and the ZIP are release-time snapshots and are not rewritten after publication (this docs copy backfills §5.2 and post-release facts).

## 1 Verdict and Scope

### 1.1 Overall verdict

3.2.1 fixes the three issues the user reported on 2026-12-20 and makes them regressable: the window title bar/taskbar, the tray and tray overflow popup, and the exe file icon are all the DroidExtend “D” icon; clicking the shortcut after minimising to the tray now lets the non-elevated second instance wake the elevated primary through a named event and bring it to the front, no longer blocked by UIPI and without an extra UAC prompt; the installer explains where a reused install directory comes from and fixes the desktop shortcut that failed to refresh on upgrade. The directory policy (`DefaultDirName` + `UsePreviousAppDir`) is unchanged, and capture/encoding, touch, display topology, the protocol and the update chain are untouched.

| # | User report | Implementation | Probe/real-device evidence | Verdict |
|---|---|---|---|---|
| 1 | Missing icons: window and tray both show the generic system icon | exe embeds an icon resource (`build.rs`); after window creation `AppIcons::apply(hwnd)` sets `ICON_SMALL` / `ICON_BIG` via `WM_SETICON`; the tray uses the `TrayIcon` small icon | `ExtractIconExW(dist/dx-app-3.2.1.exe, -1) = 1`, extracted big(32)/small(16) pixels match the `DroidExtend.ico` frames; on the final exe the non-elevated probe's `WM_GETICON` small/big RGBA SHA-256 match the ICO 16/32 frames and differ from the system default icon; title bar, taskbar, pin button and the first slot of the tray overflow popup all show the D icon | **PASS** (final-exe re-check done: non-elevated activation probe ALL_OK; tray overflow popup first cell shows the D icon) |
| 2 | Whether the install directory is hard-coded; an unknown directory seen on this machine | Directory policy unchanged (`DefaultDirName={localappdata}\Programs\{#AppName}` + `UsePreviousAppDir=yes`) with an ISS comment; the bilingual `SelectDirReuse` note appears when an old directory is reused; `[Setup] UsePreviousTasks=no` (no inherited old task state) + `desktopicon` drops `checkedonce`, so the desktop shortcut is ticked and refreshed by default on upgrade | Full-disk scan (20:30–20:38) confirmed 3.2.0 created no unknown directory and `D:\DroidExtend` has been reused since 2026-10-19; the stale desktop shortcut (2026-11-14, empty parameters) was traced to `checkedonce` + `UsePreviousTasks=yes` inheriting the old task state; real-device upgrade 3.2.0→3.2.1 **17/17** (frozen Setup, see §4.5) | **Explained** (real-device upgrade 17/17; the unknown directory awaits the user's exact path, see §6.2) |
| 3 | Shortcut fails to reopen the window after minimising to the tray | Named event `Local\DroidExtend.Activate`: the second instance calls `AllowSetForegroundWindow(ASFW_ANY)` + `SetEvent` then exits 0; the primary's listener thread posts `ShellUserEvent::Activate` and `show_window` restores and focuses; falls back to the old `FindWindowW` path when the event is unavailable | Elevated activation probe 17/17 (`uac-activate/result.json`): non-admin second instance exits 0 in 0.019 s, no UAC (`consent.exe` 0 times), window restored and foreground, rect unchanged, log has `window hidden to tray` / `window shown from tray`; final-exe non-elevated probe ALL_OK | **PASS** |

### 1.2 DoD mapping

| # | Acceptance item | Status | Evidence |
|---|---|---|---|
| 1 | exe embeds a Win32 icon resource (7 `RT_ICON` + 1 `RT_GROUP_ICON`); `ExtractIconExW` returns 1 group | Done | §3.2, §4.2, §4.3 A |
| 2 | Window title bar/taskbar icon: `AppIcons::load` (prefers `DroidExtend.ico` next to the exe, else the embedded copy) → `WM_SETICON` `ICON_SMALL` / `ICON_BIG` | Done | §3.1, §3.3, §4.3 B |
| 3 | Tray and tray overflow popup icon: `TrayIcon::load` uses the `SM_CXSMICON` small icon; `IDI_APPLICATION` / `LoadIconW` removed | Done (final-exe tray overflow popup first cell shows the D icon, see §4.3 C) | §3.1, §3.3, §4.3 C |
| 4 | Icon unit tests: `embedded_ico_parses_all_images`, `parse_ico_rejects_garbage_and_truncated_data`, `pick_entry_finds_closest_size`, `icons_load_and_drop_without_panicking` | Done (`dx-shell` 57 passed / 0 failed) | §3.1, §4.1 |
| 5 | Shortcut activation from the tray: named event `Local\DroidExtend.Activate`, `ActivateSignal::create/wait`, `signal_existing(_with_retry)`, `activate_existing` fallback chain | Done | §3.4, §4.4 |
| 6 | Primary listener thread `dx-shell-activate` → `ShellUserEvent::Activate` → `show_window` (`IsIconic` → `SW_RESTORE`, else `SW_SHOW` + `SetForegroundWindow`) | Done | §3.4, §4.4 |
| 7 | Non-admin second instance no longer triggers elevation/UAC: signals then exits 0; `gui_launch_gate` uses `instance_name()` / `activate_existing()` | Done | §3.4, §4.4 |
| 8 | Activation and single-instance unit tests: `activation_event_signal_wakes_the_primary`, `instance_suffix_filters_and_appends` and 4 more | Done | §3.4, §4.1 |
| 9 | Test hooks `DX_INSTANCE_SUFFIX` (single-instance mutex / event name suffix) and `DX_TEST_AUTO_QUIT_MS` (graceful auto-quit, testing only) | Done | §3.5 |
| 10 | Install directory policy unchanged (`DefaultDirName` + `UsePreviousAppDir=yes`); ISS comment and bilingual `SelectDirReuse` note; `InitializeWizard` shows the note when an old directory is reused | Done | §3.6, §4.5 |
| 11 | `[Setup] UsePreviousTasks=no` + `desktopicon` drops `checkedonce`; on upgrade the desktop shortcut is ticked by default and refreshed with the `gui` parameter | Done (real-device upgrade **17/17**, frozen Setup, see §4.5) | §3.6, §4.5 |
| 12 | Version and artifacts: 3.2.1 / versionCode 81 / `APP_DATE=2026-12-20`; exe, APK, Setup | Done (exe, APK and Setup all frozen, see §4.2, §7.3) | §3.7, §4.2, §7.3 |
| 13 | Regression gates: fmt / clippy / workspace tests / verify-version / English locale | passed (39 suites / 1465 passed / 0 failed / 4 ignored; fmt / clippy / tests / verify-version / EN all green; `verify-version` PASS: 3.2.1, versionCode 81, 24 literals) | §4.1 |
| 14 | Full mirror e2e | **163/163** (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; 2026-12-20 22:12:53–22:19:04, final exe `8789a59d…`) | §4.6 |
| 15 | GUI stability | 40-minute run not repeated (shorter testing at the user's request; the Stage 13 1260 s / 2400 s early-stop record stands, no PASS claimed) | §4.7 |
| 16 | Documentation and assets synced: in-app changelog (zh/en), ADR-017, devlog / CHANGELOG §81, notes, this report in Chinese and English | Done (notes hash and release facts in §5.2) | §3.7, §5.1 |
| 17 | Real-device installer upgrade 3.2.0→3.2.1 (`D:\DroidExtend`) | passed (17/17, frozen Setup; the first pass without `UsePreviousTasks=no` scored 16/17, 17/17 after the fix) | §4.5 |
| 18 | Independent verifier review | conditional PASS (BLOCKER 0; open MAJOR 0; MINOR 2; OBS 12; NIT 0; see §4.8) | §4.8 |
| 19 | Publish 3.2.1 (6 assets, stable) and CI | done (2026-12-20 23:07:53 +08, release id `490128562`; CI run `50641673379` success; release commit `63a2e82`) | §5.2 |
| 20 | Post-release backfill (§5.2, report and ZIP hashes) | done (backfill commit `c8f268d64169060d17cbc6820cc7099693fd32f5`; docs-only, `dist/` snapshots and ZIP unchanged) | §5.2 |

### 1.3 Deliverables

- **Product**: `dist/dx-app-3.2.1.exe` (5,522,944 B, SHA-256 `8789a59d3da8eb8241907a6133ac83aa51660f146a91d310ee5b556520a3c407`), `dist/DroidExtend.apk` (157,987 B, versionCode 81 / 3.2.1; only the version number changed on Android; `adb install -r` on device `d1de99c4` done), `dist/DroidExtend-Setup-3.2.1.exe` (28,328,685 B, SHA-256 `f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32`).
- **Code**: new `rust/dx-app/build.rs` (165 lines), `rust/dx-shell/src/icon.rs` (303 lines); modified `rust/dx-shell/src/{gui.rs,lib.rs,single.rs,tray.rs}`, `rust/dx-app/src/cli/gui.rs`, `tools/installer/DroidExtend.iss`, plus version and asset sync files (`rust/Cargo.toml`, `rust/Cargo.lock`, `android/AndroidManifest.xml`, `rust/dx-core/src/version.rs`, `rust/dx-core/tests/stage1_contract.rs`, `rust/dx-device/src/apk/tests.rs`, `rust/dx-device/tests/stage2_contract.rs`, `rust/dx-app/assets/{changelog_zh.txt,changelog_en.txt}`); these changes enter the repository with the 3.2.1 release commit (commit in §5.2).
- **Tests**: `dx-shell` unit tests 57 passed / 0 failed (including 4 `icon` and 6 `single` tests); full gates passed (39 suites / 1465 passed / 0 failed / 4 ignored; fmt / clippy / tests / verify-version / EN all green).
- **Documentation**: this report in Chinese and English, `dist/notes-3.2.1.release.md` (hash in §7.3), ADR-017 (zh/en), devlog and CHANGELOG §81, in-app changelog and manual (zh/en).
- **Evidence**: `docs/evidence/stage15/` (index in §7.1) and `dist/Stage15-Evidence-and-Release.zip` (hash and release facts in §5.2).

### 1.4 Not included in this stage

- In-app updates inside 3.0.2 / 3.1.0 installations: they have no update implementation and must install 3.2.1 manually once (3.2.0 can update to 3.2.1 in-app, see §6.2).
- A 40-minute GUI stability rerun (shorter testing at the user's request, see §4.7).
- Confirming and cleaning up the “unknown directory” the user mentioned: the exact path must come from the user first (see §6.2).
- Changing the install directory policy (no migration and no cleanup of old directories; only the note and the desktop-shortcut refresh).
- Android-side Java logic changes (version number only).
- Historic follow-ups such as code signing and update receipts (ADR-008) and CLI subcommand logging unification (stage 13 MINOR-1).

## 2 Background, Root Causes and Requirements

### 2.1 User words and requirements

On 2026-12-20 20:39 the user reported three items (m74231; quoted from the Stage 15 fact sheet and ADR-017):

- (1) 「软件图标丢失（窗口与托盘都显示系统通用图标）」 — “Software icons are missing (window and tray both show the generic system icon)”.
- (2) 「对安装程序安装目录是否写死、本机出现不知名目录的疑虑」 — “Doubts about whether the installer's install directory is hard-coded, and an unknown directory seen on this machine”.
- (3) 「最小化到托盘后点快捷方式无法再次打开窗口」 — “After minimising to the tray, clicking the shortcut cannot reopen the window”.

Requirements: (1) the window title bar, taskbar, tray and tray overflow popup, and the exe file icon are all the DroidExtend “D” icon; (2) explain where the install directory comes from (it is not hard-coded) and fix the related desktop shortcut that failed to refresh on upgrade; (3) clicking the shortcut after minimising to the tray re-shows and focuses the window without an extra UAC prompt.

### 2.2 Missing icons: three independent root causes

- **The exe has no icon resource**: `dx-app`'s exe carried no Win32 icon resource; `ExtractIconExW` returned 0 groups. `DroidExtend.ico` was only shipped as a file into `{app}` and referenced by the shortcuts and the Setup, never loaded by the app itself.
- **The window never sets an icon**: after tao created the window, `dx-shell` did not set a window icon (no `WM_SETICON`, tao defaults to `hIcon=0`), so the title bar and taskbar fell back to the generic system icon.
- **The tray uses the generic system icon**: `tray.rs` used `LoadIconW(0, IDI_APPLICATION=32512)`.
- The three are independent: fixing only one leaves the other two on the generic icon, so this stage fixes and verifies all three.

### 2.3 The install directory is not hard-coded

- ISS defaults to `DefaultDirName={localappdata}\Programs\{#AppName}` with `UsePreviousAppDir=yes`: a first install uses the default directory, and when an older version is detected the old directory recorded in the registry `HKLM Uninstall\{7C4E1A62-9D3B-4F58-9E21-5B7A0C3D6E14}_is1` under `Inno Setup: App Path` is reused (`/DIR=` is honoured as well).
- The user has installed DroidExtend in `D:\DroidExtend` since 2026-10-19 (old install record `App Path=D:\DroidExtend`); the 3.2.0 upgrade at 20:33 reused that directory and created no new one.
- A full-disk scan (20:30–20:38, `scan_dirs.log`) found no unknown directory created by 3.2.0; the related ones are only `D:\DroidExtend` (created 2026-10-19 23:29:21, modified 2026-12-20 21:26:41), `C:\Users\15530\AppData\Local\DroidExtend` (old 2.4.x pywebview/clr leftover created 2026-11-27), `C:\Users\15530\Desktop\DroidExtend-光标诊断-20261129-*` (old diagnostics folder), `C:\Users\15530\.config\droidextend` (token) and `D:\tmp_dx_test` (2026-12-19 05:43, suspected historic test). The “unknown directory” the user means is not yet confirmed; the user needs to name the exact path.
- **Related issue**: `[Tasks] desktopicon` had `Flags: checkedonce`, so the task was unticked on upgrade (registry `Deselected Tasks: desktopicon`) and the old public desktop shortcut (2026-11-14, empty parameters) was not refreshed; the Start-menu entry already carried the `gui` parameter.

### 2.4 Tray activation blocked by UIPI

- The primary instance self-elevates at start-up and runs as administrator (one UAC); after minimising to the tray the user clicks the shortcut to start a second instance (non-admin).
- `gui_launch_gate` detects the existing instance through the single-instance mutex and called the old `activate_existing` (`FindWindowW` + `ShowWindow`) to show the elevated primary window across processes.
- UIPI blocked it: `ShowWindow` returned 0 with `GetLastError=5` (ACCESS_DENIED); the window stayed hidden and the second instance exited silently.

### 2.5 Design principles

- Do not lower privileges and do not ask the user to run the shortcut as administrator: the cross-integrity show is done by the primary itself; the second instance only signals.
- No new dependencies: ICO parsing and `.res` generation are plain Rust; Win32 calls keep using windows-rs.
- Directory policy unchanged; only a note and the shortcut refresh are added, with no migration or cleanup of existing user directories.
- New behaviour is testable: single-instance and activation events can be isolated with `DX_INSTANCE_SUFFIX`; auto-quit uses `DX_TEST_AUTO_QUIT_MS` (testing only).

## 3 Implementation

### 3.1 Icon parsing and window/tray icons (`rust/dx-shell/src/icon.rs`, 303 lines)

- **Embedded ICO**: `EMBEDDED_ICO = include_bytes!("../../../DroidExtend.ico")`; `parse_ico` parses the 7 PNG entries (16/24/32/48/64/128/256) of ICONDIR / ICONDIRENTRY, and `pick_entry` picks the entry closest to the target size (the smaller one on a tie).
- **`AppIcons::load`**: prefers the `DroidExtend.ico` next to the exe, falling back to the embedded copy; `CreateIconFromResourceEx` (`RT_ICON_VERSION = 0x00030000`) creates the small/large icons for `SM_CXSMICON` / `SM_CXICON`; `apply(hwnd)` sets them via `WM_SETICON` (`ICON_SMALL=0`, `ICON_BIG=1`); `Drop` calls `DestroyIcon`.
- **`TrayIcon::load`**: creates the tray small icon for `SM_CXSMICON`; `handle()` feeds `NOTIFYICONDATAW.h_icon`; falls back to `LoadIconW(0, IDI_APPLICATION=32512)` only when loading fails.
- **4 unit tests**: `embedded_ico_parses_all_images`, `parse_ico_rejects_garbage_and_truncated_data`, `pick_entry_finds_closest_size`, `icons_load_and_drop_without_panicking`.

### 3.2 exe icon resource (`rust/dx-app/build.rs`, 165 lines)

- Plain Rust generates a `.res` from `../../DroidExtend.ico`: 7 `RT_ICON=3` entries (ids 1..7) + 1 `RT_GROUP_ICON=14` entry (id 1, GRPICONDIR referencing the 7 entries); `RESOURCE_MEMORY_FLAGS=0x1030`, `RESOURCE_LANG_ID=0x0409`, `RESOURCE_HEADER_SIZE=32`.
- `cargo:rustc-link-arg-bin=dx-app=<res>` links the resource into `dx-app`; non-Windows targets return early; `cargo:rerun-if-changed` watches the ICO file.
- Result: `ExtractIconExW(dist/dx-app-3.2.1.exe, -1) = 1`; Explorer and shortcuts show the D icon; `DroidExtend.ico` is now an exe build input (rebuild after changing the icon).

### 3.3 Window and tray wiring

- `rust/dx-shell/src/gui.rs` (886 lines): after creating the window, `let icons = AppIcons::load(); icons.apply(hwnd);` (`gui.rs:619-620`); `rust/dx-shell/src/lib.rs` exports the `icon` module.
- `rust/dx-shell/src/tray.rs` (661 lines): `Tray::spawn` now does `let icon = crate::icon::TrayIcon::load(); nid.h_icon = icon.handle();` (`tray.rs:457-458`), dropping `IDI_APPLICATION` / `LoadIconW`.

### 3.4 Shortcut activation from the tray

- **`rust/dx-shell/src/single.rs` (367 lines)**: new named auto-reset event `ACTIVATE_EVENT_NAME = "Local\\DroidExtend.Activate"`; `ActivateSignal::create` / `wait(timeout_ms)`; `signal_existing` (`OpenEventW EVENT_MODIFY_STATE` + `AllowSetForegroundWindow(ASFW_ANY)` + `SetEvent`) and `signal_existing_with_retry(name, attempts)`; `activate_existing(title)` signals first (5 retries) and falls back to the old `activate_existing_with_retry(title, 10)` (`FindWindowW` + `ShowWindow` + `AllowSetForegroundWindow(GetCurrentProcessId())` + `SetForegroundWindow`, `Sleep(120)` between attempts).
- **Primary**: `gui.rs`'s `run()` starts the `dx-shell-activate` listener thread: `ActivateSignal::create(&single::activate_event_name())` → `signal.wait(u32::MAX)` → `activate_proxy.send_event(ShellUserEvent::Activate)`; when the event is unavailable it logs the debug line `activation event unavailable: …`. When the event loop receives `ShellUserEvent::Activate` and no quit was requested it calls `show_window`: `IsIconic` → `SW_RESTORE`, otherwise `SW_SHOW`, then `SetForegroundWindow`, `state.visible = true`, `ui_event(UiEvent::Shown)`, and the full log records the debug line `window shown from tray` (neither concise nor full logs emit that debug line); `hide_to_tray` logs debug `window hidden to tray`.
- **Second instance**: `gui_launch_gate(raw_args)` in `rust/dx-app/src/cli/gui.rs` (4544 lines) (`cli/gui.rs:3856`): if `dx_shell::single::instance_running(&dx_shell::single::instance_name())`, it calls `dx_shell::single::activate_existing(dx_shell::WINDOW_TITLE)` and returns `CliRun { code: 0, stdout: "", stderr: "" }` directly — `ensure_elevated` is skipped, so no UAC prompt; only the real process entry `run_gui_entry` calls `gui_launch_gate`.
- **Unit tests**: `dx-shell` 57 passed / 0 failed, including 6 `single` tests (`activation_event_signal_wakes_the_primary`, `instance_suffix_filters_and_appends`, etc.).

### 3.5 Test hooks

- `DX_INSTANCE_SUFFIX`: appends a suffix to the single-instance mutex name `Local\DroidExtend.SingleInstance` and to the activation event name (ASCII alphanumerics, `-`, `_` only, at most 32 characters), none by default; second and primary must use the same suffix to activate each other.
- `DX_TEST_AUTO_QUIT_MS`: a positive value quits gracefully when reached (testing only).

### 3.6 Installer (`tools/installer/DroidExtend.iss`, 505 lines)

- **Directory policy unchanged**: `DefaultDirName={localappdata}\Programs\{#AppName}` (line 46), `DisableDirPage=no`, `UsePreviousAppDir=yes` (lines 57–58), `UsePreviousTasks=no` (line 66, no inherited old task state); a header comment explains the policy (default directory on first install, registry-recorded old directory on upgrade).
- **`[CustomMessages]` (lines 181–183)**: new `cn.SelectDirReuse` / `en.SelectDirReuse` — 「检测到已安装的旧版本，默认沿用上一次的安装位置（记录在 Windows 的“应用和功能”里，不是写死的路径）。想装到别处请点“浏览”。」 (“An older version was found, so its previous install folder is reused by default (the path is recorded in Windows "Apps & features", not hard-coded). Click Browse to install somewhere else.”)
- **`InitializeWizard` (lines 404–423)**: when `IsUsableInstallDir(RequestedDir)` and `PreviousInstallDir()` is non-empty and equal to `RequestedDir`, sets `WizardForm.SelectDirLabel.Caption` to `{cm:SelectDirReuse}` (without changing the user's choice); when `/DIR=` is unusable it falls back to `PreviousInstallDir()` or the default directory and logs it. `PreviousInstallDir` checks `Inno Setup: App Path` under HKLM64 / HKLM32 / HKCU64 / HKCU32 `Uninstall\{7C4E1A62-9D3B-4F58-9E21-5B7A0C3D6E14}_is1` in turn.
- **`[Tasks]` and `[Setup] UsePreviousTasks=no` (lines 59–66, 186–190)**: `desktopicon` drops `checkedonce`; on its own that is not enough — Inno defaults to `UsePreviousTasks=yes`, which inherits the old registry `Deselected Tasks: desktopicon`, so `[Setup]` adds `UsePreviousTasks=no` (line 66). On upgrade the desktop shortcut is ticked and refreshed by default (`{autodesktop}\DroidExtend.lnk`, `Parameters: "gui"`, `IconFilename: "{app}\DroidExtend.ico"`, line 252; in the first pass with only `checkedonce` removed the desktop shortcut was still not refreshed and the real-device upgrade scored 16/17, see §4.5); the Start-menu entry (lines 244–245) already carried `gui`.
- `AppVer` 3.2.1 (line 35).

### 3.7 Version, assets and documentation

- Version: `rust/Cargo.toml` 3.2.1 (single version source), `Cargo.lock`, `dx-core` contract tests, `AndroidManifest.xml` versionCode 81 / versionName 3.2.1, `DroidExtend.iss` AppVer 3.2.1; `verify-version` PASS on all 24 literals; `APP_DATE=2026-12-20`; `STAGE` stays at its historic value 7.
- In-app changelog (`changelog_zh.txt` / `changelog_en.txt`) gains the v3.2.1 section; the manual is unchanged.
- Stage documents: this report in Chinese and English, `dist/notes-3.2.1.release.md` (hash in §7.3), ADR-017 (zh/en), devlog and CHANGELOG §81.

## 4 Verification Results

### 4.1 Gates

| Check | Final round | Log |
|---|---|---|
| `cargo fmt --all -- --check` | exit 0 (passed) | `gates/fmt.log` |
| `cargo clippy --offline --workspace --all-targets -- -D warnings` | exit 0 (passed, 0 warnings) | `gates/clippy.log` |
| `cargo test --offline --workspace` | 39 suites / 1465 passed / 0 failed / 4 ignored (exit 0) | `gates/tests.log` |
| `cargo run --offline -p xtask -- verify-version` | `version check: PASS (3.2.1, versionCode 81, 24 literals checked)` | `build/verify_321.log`, `gates/verify-version.log` |
| `DX_SYSTEM_LANG=en cargo test --offline --workspace` | 39 suites / 1465 passed / 0 failed / 4 ignored (exit 0) | `gates/tests-en.log` |

Recorded partial facts: `dx-shell` unit tests 57 passed / 0 failed (including 4 `icon` and 6 `single` tests); `verify-version` passed all 24 literals; the exe build log says `Finished release profile [optimized] target(s) in 8.34s` and the APK build log `APK -> dist/DroidExtend.apk (0.16 MB, 8.1s total) 157987 bytes sha256 cc575668…` (`build/`). All five final-round checks (2026-12-20 22:11–22:12, `gates/summary.txt`) exited 0. The first `tests-en` round exposed a pre-existing test race (`dx-session/tests/server_loopback.rs` `new_connection_replaces_old_and_resets_client_state` counted handshake log lines without waiting); it now waits with `wait_until` (test code only, exe bytes unaffected).

### 4.2 Artifacts (frozen hashes)

| Artifact | Size | SHA-256 | Note |
|---|---|---|---|
| `dist/dx-app-3.2.1.exe` | 5,522,944 B | `8789a59d3da8eb8241907a6133ac83aa51660f146a91d310ee5b556520a3c407` | Built 2026-12-20 21:50:56; carries 7 `RT_ICON` + 1 `RT_GROUP_ICON` icon resources and the v3.2.1 changelog asset; `ExtractIconExW(…, -1) = 1`, extracted big(32)/small(16) pixels match the `DroidExtend.ico` frames; +72,704 B over 3.2.0's 5,450,240 B |
| `dist/DroidExtend.apk` | 157,987 B | `cc5756684c433009cc57429a97f1c9072e6d594ce3646cefc7733d6b52ccc45d` | versionCode 81 / versionName 3.2.1, only the version number changed on Android; `adb install -r` on device `d1de99c4` done |
| `dist/DroidExtend-Setup-3.2.1.exe` | 28,328,685 B | `f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32` | Built 2026-12-20 22:34 (`build_setup_final.log`); embeds the README and assets finalised after 22:32, frozen before publication |
| `dist/notes-3.2.1.release.md` | 27,285 | `ebc57e0cc9534a7be7c6922e751877e7ee238e8ed097cbf9d1121f26b55946c3` | Release body (Chinese and English merged; checksum table appended by `release`) |
| `dist/Stage15-AcceptanceReport-zh.md` / `-en.md` | — | see §5.2 backfill | Release snapshots of this report |
| `dist/Stage15-Evidence-and-Release.zip` | — | see §5.2 backfill | Evidence archive |

The hashes of the release-snapshot reports, the ZIP and `verifier-report.md` are backfilled into §5.2 after publication (to avoid self-reference) and are deliberately not listed in this table.

### 4.3 Icon and tray verification

**A. exe icon resource (`build/`, `ExtractIconExW` check log)**: `groups 1 extracted 2`; `big_sha 8834d345c56c8371…` matches the `DroidExtend.ico` 32 px frame (`match True`); `small_sha 4aa6e0272267f53b…` matches the 16 px frame (`match True`).

**B. Final-exe non-elevated activation probe (`probe/`, 22:01–22:02, ALL_OK)**:

- First pid 35156, hwnd `0x4304f4`, visible, rect `[256,256,1270,934]`; `WM_GETICON` small=`0x199d0c9f`, big=`0x1f50050f` (window-class icons small/big both `0x0`).
- RGBA SHA-256: small `4aa6e0272267f53bc46baa327b990770cec8996e64ba18170ea6fbb6d60ea47a` (nonzero_alpha 252) matches the ICO 16 px frame; big `8834d345c56c8371f409b6f9f5da1ec421cccffb1a3a4ab176f753ce341ea11a` (nonzero_alpha 1008) matches the ICO 32 px frame; both differ from the system default icon (`0c0963d1…`).
- Still alive 1.16 s after hiding to the tray; the second instance pid 38200 exits 0 within 0.02 s; the window is visible again with an unchanged rect; auto-exit code 0 at 45.22 s; the 11-line log contains `window hidden to tray`, `window shown from tray` and `收尾完成，退出。` (cleanup finished, exiting).

**C. Title bar / taskbar / tray overflow**: screenshots on the 21:43 build `4d6279d1` show the D icon in the title bar, taskbar and pin button; the UIA `InvokePattern` overflow popup (`TopLevelWindowForOverflowXamlIsland` rect `2097,1347,293,193`, 「显示隐藏的图标」 / Show hidden icons) shows the D icon in its first slot (`tray2/02-overflow-open.png`, `crop-overflow.png`); two hidden-to-tray runs: `tray/result.json` (pid 37012, hidden=true, exit=0, log_exists=true) and `tray2/result.json` (pid 33224, hidden=true, exit=0). On the final exe the re-check is done: `probe_tray2.py` (22:04, pid 33224) opened the 「显示隐藏的图标」 (Show hidden icons) overflow popup and its first cell shows the D icon (`tray2/02-overflow-open.png`, `crop-overflow.png`); the non-elevated activation probe was also re-run ALL_OK on the final exe (`probe/`).

### 4.4 Elevated activation verification (17/17)

- **Run**: 2026-12-20 21:59:20–22:00:40, final exe; administrator primary (pid 28864) + non-admin second instance with the `gui` parameter; evidence `uac-activate/result.json` (originally `act_elev/result.json`), `uac-activate/probe-elev-activate.log`, screenshots `elev-01-visible.png`, `elev-02-hidden.png`, `elev-03-reactivated.png`.
- **All 17 checks pass**: `elevated_launch_accepted` (pid 28864), `window_created` (hwnd `0xf00b36` = 15731510), `window_visible_at_start`, `primary_is_elevated`, `elevated_close_posted` (`WM_CLOSE` → minimise to tray), `hidden_to_tray_alive`, `second_instance_exits_zero` (rc=0, dt=0.019 s), `second_instance_fast_no_uac` (0.019 s), `window_reactivated`, `rect_preserved` (`[128,128,1142,806]` → same), `window_foreground` (`0xf00b36`), `no_new_uac_prompt` (`[]`), `auto_quit_graceful`, `log_hidden_to_tray`, `log_shown_from_tray`, `log_clean_shutdown`, `no_uac_at_all` (`[]`).
- **Log**: `21:59:20 DroidExtend v3.2.1 启动` → `dx-shell stage 7 starting` → `window created hwnd=0xf00b36` → `webview built` → `tray icon ready` → `21:59:21 window hidden to tray` → `21:59:22 window shown from tray` → `22:00:40 shutdown requested: Quit` → `收尾完成，退出。`
- **Conclusion**: the non-admin second instance exits in 0.019 s with no UAC (`consent.exe` 0 times); the primary window is restored from the tray and brought to the foreground with its position and size unchanged.

### 4.5 Real-device installer upgrade (3.2.0 → 3.2.1)

- **Plan**: run `dist/DroidExtend-Setup-3.2.1.exe` over the existing 3.2.0 install at `D:\DroidExtend`; check: `/SILENT` without `/DIR` reuses `D:\DroidExtend` and creates no new directory; the `SelectDirReuse` note is set by `InitializeWizard` when reusing the old folder (wording in §3.6; `/SILENT` shows no wizard pages); the desktop shortcut is refreshed with the `gui` parameter; after the upgrade `--version` is 3.2.1, the exe has an icon resource and launches/exits cleanly.
- **First pass (provisional Setup, 22:21, 28,323,696 B `426b1007…`)**: **16/17**, the only failure being `desktop_lnk_args_gui` — the public desktop shortcut parameters were still empty. Root cause: Inno defaults to `UsePreviousTasks=yes`, inheriting `Deselected Tasks: desktopicon` from 3.2.0's registry entry, so removing `checkedonce` alone was not enough. Fix: add `UsePreviousTasks=no` to the ISS `[Setup]` (evidence `upgrade-pass1/`).
- **Second pass (provisional Setup, 22:24, 28,323,701 B `3b535b6e…`)**: **17/17** (evidence `upgrade-pass2-provisional/`).
- **Final pass (frozen Setup, 22:34, 28,328,685 B `f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32`)**: first restored `D:\DroidExtend` to 3.2.0 with `dist/DroidExtend-Setup-3.2.0.exe` silently and reset the public desktop shortcut to the 3.2.0-era empty parameters (a non-admin process cannot write the public desktop, so this was done elevated through `WScript.Shell` and read back as `args=''`); then ran the frozen final Setup silently through the elevation service (no `/DIR`): **17/17** (`result.json` `all_ok=true`, evidence `upgrade-final/`) — Setup exit code 0 (2.91 s); `D:\DroidExtend\DroidExtend.exe` changed from 3.2.0 `d8b829f3…` (`icon_count=0`) to 3.2.1 `8789a59d…` (`icon_count=1`); the install folder stayed `D:\DroidExtend` (`d_root` has only `D:\DroidExtend`, no new folder under `AppData\Local\Programs`); registry `DisplayVersion` 3.2.0→3.2.1; the public desktop shortcut `Parameters` changed from empty to `gui` with the correct target/icon; the main Start-menu shortcut has `gui`; the Setup log shows `DestDir=D:\DroidExtend`; the upgraded 3.2.1 launched and exited cleanly in 9.16 s (`--version` 3.2.1). The user machine's `D:\DroidExtend` is now 3.2.1.
- **Boundary**: the interactive installer wizard was not exercised in this round (the `SelectDirReuse` note was verified by the verifier with an identically structured `probe.iss` GUI experiment on Inno 6.7.3, see verifier OBS-1); the silent upgrade path is covered by the 17/17 run.

### 4.6 Full mirror e2e

**163/163**: mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; 2026-12-20 22:12:53–22:19:04, final exe `8789a59d…` (`summary.json`); evidence `e2e/`.

### 4.7 Stability

At the user's request (m73376 “缩短测试时间” — shorten the testing time) this round did not repeat the 40-minute GUI stability run and did not run a separate short one; 3.2.1 only touches the icon resources, the tray activation event and the installer script, leaving capture/encoding, touch, display and the update chain unchanged. The Stage 13 record stands: on 3.1.0 the GUI stability run stopped early at 1260 s / 2400 s (21 minutes) with 43 samples alive, 4 interactions normal and RSS 27.15 MB; Stage 11 once completed a full 40 minutes on 3.0.1 (2403.8 s, 80 samples). This item is recorded as “not repeated”, not PASS.

### 4.8 Independent review

**conditional PASS**: BLOCKER 0; open MAJOR 0; MINOR 2 (the `UsePreviousTasks=no` side effect and the `SelectDirReuse` note not updating after browsing, both recorded in §6.2 and non-blocking); OBS 12; NIT 0. The full report is `docs/evidence/stage15/verifier-report.md`.

## 5 Publishing

### 5.1 Release plan

- **Version**: `3.2.1` (stable, not a prerelease); versionCode 81; `APP_DATE=2026-12-20`; `STAGE` stays at its historic value 7 / `gui-app-integration`.
- **6 assets**: `DroidExtend-Setup-3.2.1.exe` (default), `DroidExtend.apk` (default), `dx-app-3.2.1.exe`, `Stage15-AcceptanceReport-zh.md`, `Stage15-AcceptanceReport-en.md`, `Stage15-Evidence-and-Release.zip`.
- **Release command**: `cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- release 3.2.1 --notes dist/notes-3.2.1.release.md --asset dist/dx-app-3.2.1.exe --asset dist/Stage15-AcceptanceReport-zh.md --asset dist/Stage15-AcceptanceReport-en.md --asset dist/Stage15-Evidence-and-Release.zip --branch rust-rewrite` (environment: `GIT_EXE` pointing to the local git.exe, `DX_UPLOAD_PROXY=http://127.0.0.1:7897`; Setup/APK are default assets and are not passed with `--asset` again).
- **Retained**: the 2.4.9, 3.0.0, 3.0.1, 3.0.2, 3.1.0 and 3.2.0 installers, branches and tags remain available for rollback.
- **Release body**: `dist/notes-3.2.1.release.md` (Chinese and English merged, separated by `---`; the checksum table is appended by `release`; size and SHA-256 in §7.3).

### 5.2 Release facts

- **Release**: 2026-12-20 23:07:53 +08 (API `published_at` `2026-12-20T15:07:53Z`, `created_at` `15:07:43Z`); release id `490128562`; tag `v3.2.1` (annotated tag object `0abbd32afdb72aadc319d99376f26c6dfc13327e`, tagger `Void_Blank`, 23:07:21 +08); release commit `63a2e82fc1f79d517f1a0df83cb95ad81e5f0055` (parent `3c1b6d0`, committed 2026-12-20 23:07:20 +08, subject “DroidExtend 3.2.1 — Stage 15: window/tray/file icons, shortcut activation from the tray, and installer directory note”); URL https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.1 ; stable release (`prerelease=false`, `draft=false`, no beta warning); `/releases/latest` returns `v3.2.1` (id `490128562`); body 22,546 characters with the `### 校验` table appended (6 rows; sizes and SHA-256 match the API digests and local files one by one); `rust-rewrite` remote = `63a2e82`.
- **6 assets** (API size / sha256 match the local files one by one; all `uploaded`): `DroidExtend-Setup-3.2.1.exe` 28,328,685 B `f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32`; `DroidExtend.apk` 157,987 B `cc5756684c433009cc57429a97f1c9072e6d594ce3646cefc7733d6b52ccc45d` (versionCode 81 / 3.2.1); `dx-app-3.2.1.exe` 5,522,944 B `8789a59d3da8eb8241907a6133ac83aa51660f146a91d310ee5b556520a3c407`; `Stage15-AcceptanceReport-zh.md` 45,271 B `aeefffceb00ca71d01cbd5e1e90cd609c6c272f89e5fa1eae8337b0c4b4acbf1`; `Stage15-AcceptanceReport-en.md` 48,958 B `d59072f82a825e82c1d44375bc1df95bd48464b4887bdac8adb140e6466ac132`; `Stage15-Evidence-and-Release.zip` 34,644,049 B `9bd1eb2e6344f68530e7438fc2b1dbe385d4c59276af19872381a0a0ca137261`.
- **CI**: `Rust CI` run [`50641673379`](https://github.com/Blank2007/DroidExtend/actions/runs/50641673379) (head `63a2e82`, created 2026-12-20T15:07:41Z = 23:07:41 +08, updated 15:11:50Z = 23:11:50 +08) **completed success**; the single job `156263031851` “Rust baseline (fmt, clippy, test, xtask)” passed all 11 steps (Check formatting; Lint clippy warnings are errors; Build and run tests; Minimal dx-app binary smoke; xtask version/consistency/hash; xtask build/release dry-run plans; xtask check full workspace tests); passed on the first run with no fix-forward; 3.2.0's runs `50604604707` (failure) → `50606353692` (success) are unchanged.
- **Backfill commit and doc links**: `c8f268d64169060d17cbc6820cc7099693fd32f5` (docs-only; parent `63a2e82`); release records, GitHub API snapshots and CI logs are in `docs/evidence/stage15/release/` (`release-record.md`, `github-*.json`, `ci-job-156263031851.log`; post-release additions, not in the ZIP); the published `dist/` snapshots and ZIP are unchanged (`dist/Stage15-AcceptanceReport-zh.md` 45,271 B, `-en.md` 48,958 B, `dist/Stage15-Evidence-and-Release.zip` 34,644,049 B, hashes identical to release time).
- **Backfill scope**: this section, the header status and §1.2, `docs/evidence/stage15/release/`, README / README.en, ADR-017 (zh/en), devlog / CHANGELOG §81.3; the published `dist/Stage15-*` snapshots and the ZIP are not rewritten.

## 6 Remaining Items and Boundaries

### 6.1 Stage 14 carry-over mapping

| Item | Stage 15 status |
|---|---|
| The three user reports (icons; install directory note and shortcut refresh; shortcut activation from the tray) | **Done**: window/taskbar/tray/file icons are the D icon; the installer shows the `SelectDirReuse` note when reusing an old directory; `[Setup] UsePreviousTasks=no` + `desktopicon` drops `checkedonce`; the shortcut wakes the primary through the named event without UAC (§3, §4.3, §4.4); shipping with 3.2.1 (§5.2) |
| 40-minute stability | Not repeated (shorter testing at the user's request; the Stage 13 1260 s / 2400 s early-stop record stands, see §4.7) |
| In-app updates in 3.0.2 / 3.1.0 | Still open: 3.0.2 / 3.1.0 have no update implementation and must install 3.2.1 manually once; 3.2.0 can update to 3.2.1 in-app (§6.2) |
| CLI subcommand logging (stage 13 MINOR-1) | Still open (not touched here; a 3.1.1 candidate) |
| Code signing / update receipts (ADR-008) | Still follow-up (§1.4, §6.2) |
| Real UAC upgrade/uninstall, clean-machine install, full Rust crate licensing | Still open |

### 6.2 Known limitations and observations

- **Stability not repeated**: testing was shortened at the user's request; the 40-minute GUI stability run was not repeated this round, the Stage 13 1260 s / 2400 s early-stop record stands, and no PASS is claimed (§4.7).
- **Install directory — unknown directory awaits the user's exact path**: the full-disk scan (20:30–20:38) found no unknown directory created by 3.2.0; the related ones are only `D:\DroidExtend` (since 2026-10-19), `C:\Users\15530\AppData\Local\DroidExtend` (old 2.4.x leftover created 2026-11-27), the old desktop diagnostics folder, `C:\Users\15530\.config\droidextend` (token) and `D:\tmp_dx_test` (2026-12-19 05:43, suspected historic test). The “unknown directory” the user means is not yet confirmed; the user needs to name the exact path (see §2.3).
- **3.0.2 / 3.1.0 cannot update in-app**: they have no update implementation and must run `DroidExtend-Setup-3.2.1.exe` manually once; 3.2.0 can check for updates, download and install 3.2.1 in-app.
- **The 3.2.1 real-device upgrade was verified on `D:\DroidExtend`**: this is the user machine's existing install location; a first install on a clean machine (which still defaults to `{localappdata}\Programs\DroidExtend`) was not verified.
- **The tray overflow icon depends on Windows settings**: whether hidden icons are shown and how the overflow panel sorts and pins them is up to the system; this stage only guarantees the tray and overflow popup use the D icon (`tray2/` screenshots).
- **`Local` named events are valid only within the current session**: activation events do not cross sessions or remote sessions; the second instance then falls back to the old `FindWindowW` path (which may still be blocked by UIPI).
- **With a non-empty `DX_INSTANCE_SUFFIX`**: the second and primary instances must use the same suffix to activate each other; none by default.
- **`DroidExtend.ico` is now an exe build input**: rebuild after changing the icon; `build.rs` applies to Windows targets only and skips icon resources on non-Windows targets.
- **Icon source order**: `AppIcons::load` prefers `DroidExtend.ico` next to the exe and uses the embedded copy when missing; replacing that ico changes the window/tray icon (by design).
- **When the `SelectDirReuse` note appears**: only when the reused directory equals `PreviousInstallDir()`; it does not appear when `/DIR=` points elsewhere or the user clicks 「浏览」 (Browse). The note is set once in `InitializeWizard`, so after clicking Browse to pick another folder the text does not update (cosmetic only; recorded as a 3.2.2 candidate, verifier MINOR-2).
- **The desktop shortcut is ticked by default on upgrade**: `UsePreviousTasks=no` does not inherit the old task state, and after dropping `checkedonce` it is ticked and refreshed on upgrade; if the user clears it manually it is not refreshed (normal Inno behaviour). Side effect: a user who deliberately unticked the desktop shortcut earlier will see it re-ticked and recreated on upgrade (verifier MINOR-1; it can be unticked again in the wizard).
- **`DX_TEST_AUTO_QUIT_MS` is testing only**: production runs without the variable have no auto-quit behaviour.
- **exe size**: grew from 3.2.0's 5,450,240 B to 5,522,944 B (+72,704 B) because of the icon resources and the activation event code.

### 6.3 Verification boundary

- The non-elevated activation probe, the elevated activation probe and the exe icon resource check ran on the final exe `8789a59d…`; the title bar/taskbar/tray overflow screenshots come from the 21:43 build `4d6279d1`, with the final-exe re-check done: the `probe_tray2.py` run (22:04, pid 33224) opened the 「显示隐藏的图标」 (Show hidden icons) overflow popup and its first cell shows the D icon (`tray2/02-overflow-open.png`, `crop-overflow.png`); the non-elevated activation probe was also re-run ALL_OK on the final exe (`probe/`).
- The elevated activation probe uses an administrator primary + a non-admin second instance, covering the UIPI case; Windows session switching, multiple desktops and remote sessions were not covered.
- The real-device upgrade ran only on the user machine's `D:\DroidExtend` with `/SILENT` (17/17, frozen Setup, see §4.5); a clean install, interactive wizard and uninstall/rollback were not covered.
- Full mirror e2e **163/163**; the 40-minute stability run was not repeated (§4.7); independent verifier verdict: conditional PASS (BLOCKER 0; open MAJOR 0; MINOR 2; OBS 12).
- The independent verifier report `docs/evidence/stage15/verifier-report.md` is authoritative.

## 7 Evidence and Reproduction

### 7.1 Directory

`docs/evidence/stage15/`:

| Directory / file | Content |
|---|---|
| `EVIDENCE-INDEX.md` / `INVENTORY.txt` / `SUMMARY.md` | Evidence index, file inventory, summary |
| `build/` | bump, exe/APK/Setup build logs, `verify-version` log, exe icon resource check log and artifact hashes |
| `gates/` | Final gate logs (fmt / clippy / tests / verify-version / tests-en) and summary |
| `probe/` | Non-elevated activation probe script, `result.json`, `DroidExtend.log`, screenshots |
| `uac-activate/` | Elevated activation probe script, `result.json` (originally `act_elev/result.json`, 17/17), `DroidExtend.log`, `probe-elev-activate.log`, `elev-01-visible.png` / `elev-02-hidden.png` / `elev-03-reactivated.png` |
| `tray/` | Tray hiding and overflow popup screenshots (`01-before-popup.png`, `02-popup.png`, `03-after-close.png`, `uia-overflow.png`, `crop-*.png`, `tray2/02-overflow-open.png`, `crop-overflow.png`), `result.json` |
| `upgrade-final/` | Real-device 3.2.0→3.2.1 upgrade evidence with the frozen Setup (`f89a373d…`): `probe.log`, `result.json` 17/17, `setup-install.log`, `data/` |
| `upgrade-pass1/`, `upgrade-pass2-provisional/` | First-pass failure (16/17, `desktop_lnk_args_gui`) and the provisional-Setup 17/17 evidence |
| `e2e/` | Full mirror e2e log, summary and phase directories |
| `scripts/` | Probe, gate, icon-check, e2e and archive scripts |
| `release/` | Release snapshots (README/notes), release record `release-record.md`, GitHub API snapshots and CI logs (post-release additions, not in the ZIP/MANIFEST) |
| `verifier-report.md` | Independent verifier report |

### 7.2 Reproduction commands

- Gates: under `rust/`, run `cargo fmt --all -- --check`, `cargo clippy --offline --workspace --all-targets -- -D warnings`, `cargo test --offline --workspace`, `cargo run --offline -p xtask -- verify-version`, `DX_SYSTEM_LANG=en cargo test --offline --workspace` in turn; logs and scripts in `gates/`, `scripts/`.
- Build: `cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- build exe|apk|all`; Setup, after the README is finalised: `cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- build installer` (target name `installer`, not `setup`); logs in `build/`.
- exe icon resource check: call `ExtractIconExW(path, -1)` on `dist/dx-app-3.2.1.exe` for the icon group count, extract big(32)/small(16) pixels and compare with the matching `DroidExtend.ico` frames (log in `build/`, script in `scripts/`).
- Non-elevated activation probe: launch the final exe (`DX_TEST_AUTO_QUIT_MS` auto-exit), `WM_CLOSE` to hide to the tray, launch a second instance with the `gui` parameter, check `WM_GETICON` pixels, window restore, rect and logs (`probe/`, script in `scripts/`).
- Elevated activation probe: start the primary as administrator (one UAC), start the second instance with the `gui` parameter as non-admin, check no new UAC, window restore and foreground, logs (`uac-activate/`; `result.json` 17/17).
- Tray overflow: invoke the UIA `InvokePattern` on 「显示隐藏的图标」 (Show hidden icons) to open the overflow popup and capture screenshots (`tray/`).
- Real-device upgrade: run `dist/DroidExtend-Setup-3.2.1.exe` over the 3.2.0 install at `D:\DroidExtend`; check the shortcut, icon and version (`upgrade-final/`).
- Full e2e: `e2e/` (invokes `D:\probe_test\stage11-e2e\real11_full.py --phase all`).
- Release: `cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- release 3.2.1 --notes dist/notes-3.2.1.release.md --asset … --branch rust-rewrite`.
- Test hooks: `DX_INSTANCE_SUFFIX` (isolate the single-instance mutex and activation event name), `DX_TEST_AUTO_QUIT_MS` (graceful auto-quit).

### 7.3 Frozen hashes

| File | Size | SHA-256 |
|---|---|---|
| `dist/dx-app-3.2.1.exe` | 5,522,944 B | `8789a59d3da8eb8241907a6133ac83aa51660f146a91d310ee5b556520a3c407` |
| `dist/DroidExtend.apk` | 157,987 B | `cc5756684c433009cc57429a97f1c9072e6d594ce3646cefc7733d6b52ccc45d` |
| `dist/DroidExtend-Setup-3.2.1.exe` | 28,328,685 B | `f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32` |
| `dist/notes-3.2.1.release.md` | 27,285 | `ebc57e0cc9534a7be7c6922e751877e7ee238e8ed097cbf9d1121f26b55946c3` |
| `DroidExtend.ico` (build input) | 27,428 B | `1a257bec557661fa70ce96c0d039767a032f9f1b11bc00a3690871a2e3891d8f` |

The hashes of `dist/Stage15-AcceptanceReport-{zh,en}.md`, `dist/Stage15-Evidence-and-Release.zip` and `docs/evidence/stage15/verifier-report.md` are recorded in §5.2 (to avoid report/ZIP/verifier-report self-reference); per-file hashes of the evidence directory are in `EVIDENCE-INDEX.md`, `INVENTORY.txt` and `MANIFEST.sha256` (the post-release additions `release/release-record.md`, GitHub API snapshots and CI logs are not in the ZIP/MANIFEST).

## 8 Conclusion and Follow-up

1. 3.2.1 delivers the three fixes the user reported on 2026-12-20: window title bar/taskbar/tray/tray overflow/file icons are all the D icon; clicking the shortcut after minimising to the tray lets the non-elevated second instance wake the elevated primary through a named event and bring it to the front with no extra UAC; the installer explains where a reused directory comes from and fixes the desktop shortcut that failed to refresh on upgrade.
2. Implementation: `rust/dx-shell/src/icon.rs` (embedded ICO, `parse_ico` / `pick_entry`, `AppIcons` / `TrayIcon`, `WM_SETICON`) + `rust/dx-app/build.rs` (plain-Rust `.res`, 7 `RT_ICON` + 1 `RT_GROUP_ICON`) + `single.rs` (`Local\DroidExtend.Activate` event, `signal_existing(_with_retry)`, `activate_existing`) + `gui.rs` (listener thread, `ShellUserEvent::Activate`, `show_window`) + `cli/gui.rs` (`gui_launch_gate`, `DX_TEST_AUTO_QUIT_MS`) + `DroidExtend.iss` (`SelectDirReuse`, `[Setup] UsePreviousTasks=no`, `desktopicon` without `checkedonce`, directory policy unchanged).
3. Verification: on the final exe the exe icon resource check passed, the non-elevated activation probe is ALL_OK (`WM_GETICON` matches the ICO 32/16 frames and differs from the system default icon), the elevated activation probe is 17/17 (0.019 s exit, no UAC, window restored and foreground), `dx-shell` unit tests 57 passed / 0 failed, `verify-version` PASS (3.2.1, versionCode 81, 24 literals); final gates passed (39 suites / 1465 passed / 0 failed / 4 ignored), final-exe icon/tray probes re-checked (non-elevated probe ALL_OK; tray overflow popup first cell shows the D icon), full mirror e2e **163/163**, real-device installer upgrade **17/17** (frozen Setup, after the `UsePreviousTasks=no` fix), independent verifier conditional PASS (BLOCKER 0; open MAJOR 0; MINOR 2); the 40-minute stability run was not repeated at the user's request (§4.7).
4. Note for users: 3.0.2 / 3.1.0 must install 3.2.1 manually once, while 3.2.0 can update to 3.2.1 in-app; the install directory is not hard-coded — an upgrade reuses the previous install location and says so in the wizard; if an “unknown directory” is still seen, please name its exact path so it can be confirmed (§6.2).
5. Publishing: 3.2.1 stable was released on 2026-12-20 23:07:53 +08 (release id `490128562`, tag `v3.2.1`, release commit `63a2e82`, CI run `50641673379` success); see §5.2. Only docs were backfilled after release; the `dist/` snapshots and ZIP are unchanged.
6. Follow-up candidates: the user confirms the exact path of the unknown directory; a 40-minute stability run when needed; code signing and update receipts (ADR-008); CLI subcommand logging unification (stage 13 MINOR-1); real UAC upgrade/uninstall and clean-machine install; whether to clean up the old 2.4.x leftover directory (`AppData\Local\DroidExtend`).
