# DroidExtend 3.2.1 — 阶段 15：修复窗口/托盘/文件图标、托盘后快捷方式激活与安装目录提示

这是 3.2.0 之后的正式版（非预发布）。3.2.1 修复三处用户反馈：① 软件图标丢失——窗口、任务栏、托盘与文件图标统一为 DroidExtend 的 D 图标；② 最小化到托盘后点快捷方式无法重新打开窗口——已提权主实例在托盘时由非提权第二实例经命名事件唤醒并前置，不再被 UIPI 拦截，也不弹 UAC；③ 安装目录说明与桌面快捷方式刷新——安装目录不是写死的，检测到旧版本时沿用上一次的安装位置并在向导中说明；升级时桌面快捷方式默认保持勾选并刷新。采集/编码、触摸、显示拓扑、协议与更新链均未改动；**3.2.0、3.1.0、3.0.2、3.0.1、3.0.0 与 2.4.9 的安装包、分支与 tag 仍保留，可随时回退。**

> **重要：3.0.2 与 3.1.0 本身没有更新实现（点「检查更新」会报「act checkUpdate 未实现」），无法通过程序内更新升级到 3.2.1。请先手动下载并安装一次 `DroidExtend-Setup-3.2.1.exe`；3.2.0 可以直接在程序内检查更新、下载并安装 3.2.1。**

## 这个版本包含什么

- **窗口、托盘与文件图标**：`dx-app` 的 exe 以前没有 Win32 图标资源，窗口未设置图标（tao 默认 `hIcon=0`），托盘使用系统通用图标（`IDI_APPLICATION`）。现在新增 `rust/dx-shell/src/icon.rs` 内嵌 `DroidExtend.ico`（7 个尺寸 16/24/32/48/64/128/256），`AppIcons::load` 优先读取 exe 同目录的 `DroidExtend.ico`、否则用内嵌副本，按 `SM_CXSMICON` / `SM_CXICON` 生成图标并以 `WM_SETICON` 设置 `ICON_SMALL` / `ICON_BIG`；`TrayIcon` 使用小图标并在 `Drop` 时释放；新增 `rust/dx-app/build.rs`（纯 Rust 生成 `.res`，7 个 `RT_ICON` + 1 个 `RT_GROUP_ICON`）把图标嵌入 exe，资源管理器中的文件图标也随之为 D 图标。
- **托盘后快捷方式激活（不触发 UAC）**：以前主实例以管理员身份运行（启动一次 UAC 自提权），隐藏到托盘后点快捷方式启动的非提权第二实例会调用 `ShowWindow` 跨进程显示主窗——被 UIPI 拦截（`ShowWindow` 返回 0、`GetLastError=5`），窗口一直藏着，第二实例静默退出。现在 `rust/dx-shell/src/single.rs` 新增命名自动重置事件 `Local\DroidExtend.Activate`：第二实例先 `AllowSetForegroundWindow(ASFW_ANY)` 并 `SetEvent`，然后退出 0（不再提权、不弹 UAC）；主实例监听线程等待事件并向事件循环投递 `ShellUserEvent::Activate`，`gui.rs` 调用 `show_window`（最小化则 `SW_RESTORE`，否则 `SW_SHOW` + `SetForegroundWindow`，日志 debug 行 `window shown from tray`）；事件不可用时回退旧的 `FindWindowW` 路径。
- **安装目录说明与桌面快捷方式刷新**：安装目录不是写死的——ISS 默认 `{localappdata}\Programs\{AppName}`，`UsePreviousAppDir=yes` 在检测到旧版本时沿用注册表（「应用和功能」/ Apps & features 记录）里的旧安装位置，所以从 3.2.0 升级会沿用你原来的目录（例如 `D:\DroidExtend`）；安装向导现在会在复用旧目录时在目录页显示提示「检测到已安装的旧版本，默认沿用上一次的安装位置（记录在 Windows 的「应用和功能」里，不是写死的路径）。想装到别处请点「浏览」。」。另外 `[Tasks] desktopicon` 去掉了 `checkedonce` 且 `[Setup]` 设了 `UsePreviousTasks=no`（不再继承旧版的任务勾选状态），升级时桌面快捷方式默认保持勾选并刷新为带 `gui` 参数的新快捷方式（以前升级时任务被取消勾选，旧桌面快捷方式过期）。
- **版本号**：3.2.1 / versionCode 81（`APP_DATE=2026-12-20`）；`STAGE` 仍为历史值 7；一次 UAC、无 PowerShell/cmd 窗口和两档日志保持不变。
- **产物**：`dx-app-3.2.1.exe` 5,522,944 B / SHA256 `8789a59d3da8eb8241907a6133ac83aa51660f146a91d310ee5b556520a3c407`（含 3.2.1 更新日志资源）；`DroidExtend.apk` 157,987 B / SHA256 `cc5756684c433009cc57429a97f1c9072e6d594ce3646cefc7733d6b52ccc45d`（versionCode 81 / versionName 3.2.1；Android 侧仅版本号变化）；`DroidExtend.ico` 27,428 B / SHA256 `1A257BEC557661FA70CE96C0D039767A032F9F1B11BC00A3690871A2E3891D8F`。`DroidExtend-Setup-3.2.1.exe`、本发布说明、Stage15 报告与证据 ZIP 的最终大小和 SHA256 以正文末尾由 `cargo xtask release` 在发布时自动追加的「校验」表为准。
- **兼容性**：`settings.json` 旧键全部保留；协议、28 个 action、日志文件位置与轮转（2 MB → `.1`）不变；APK versionCode 81 可覆盖安装旧版 APK。

## 相对 3.2.0 的改动

- 新增 `rust/dx-shell/src/icon.rs`：`include_bytes!("../../../DroidExtend.ico")`、`parse_ico` / `pick_entry`、`AppIcons::load` / `apply(hwnd)`、`TrayIcon::load`，失败时才回退系统通用图标。
- 新增 `rust/dx-app/build.rs`：纯 Rust 由 `DroidExtend.ico` 生成 `.res`（7 个 `RT_ICON` + 1 个 `RT_GROUP_ICON`），`cargo:rustc-link-arg-bin=dx-app` 嵌入 exe。
- `rust/dx-shell/src/{tray.rs,gui.rs,lib.rs}`：`tray.rs` 去掉 `IDI_APPLICATION` / `LoadIconW` 改用 `TrayIcon`；`gui.rs` 在窗口创建后调用 `AppIcons::apply(hwnd)` 并处理 `ShellUserEvent::Activate`；`lib.rs` 导出 `icon` 模块。
- `rust/dx-shell/src/single.rs` 与 `rust/dx-app/src/cli/gui.rs`：新增 `Local\DroidExtend.Activate` 事件、`ActivateSignal`、`activate_existing` / `signal_existing_with_retry`、`instance_name()`；`gui_launch_gate` 改用事件激活；测试钩子 `DX_INSTANCE_SUFFIX`（单实例 mutex / 事件名后缀）与 `DX_TEST_AUTO_QUIT_MS`（自动优雅退出，仅测试）。
- `tools/installer/DroidExtend.iss`：顶部注释说明目录策略；`[CustomMessages]` 新增 `cn.SelectDirReuse` / `en.SelectDirReuse` 并在 `InitializeWizard` 中复用旧目录时显示；`[Tasks] desktopicon` 去掉 `checkedonce`；`[Setup] UsePreviousTasks=no`（不继承旧版任务状态）；桌面快捷方式参数 `gui`、图标 `{app}\DroidExtend.ico`。
- 版本字面量与更新日志：`rust/Cargo.toml`（3.2.1）、`rust/Cargo.lock`、`android/AndroidManifest.xml`（versionCode 81 / versionName 3.2.1）、`rust/dx-core/src/version.rs`、`rust/dx-core/tests/stage1_contract.rs`、`rust/dx-device/src/apk/tests.rs`、`rust/dx-device/tests/stage2_contract.rs`、`rust/dx-app/assets/{changelog_zh.txt,changelog_en.txt}`（v3.2.1 条目）。
- 修复：`dx-app` 的 exe 没有图标资源、窗口没有图标、托盘用系统通用图标；隐藏到托盘后点快捷方式无法重新显示提权主窗（UIPI 拦截 `ShowWindow`）；升级时桌面快捷方式任务被取消勾选导致快捷方式过期。

## 资产

- `DroidExtend-Setup-3.2.1.exe` — Windows 安装程序（推荐；Inno Setup；安装后为 `DroidExtend.exe`；安装本身仍会弹一次 UAC）。
- `DroidExtend.apk` — 手机端 APK（versionCode 81 / versionName 3.2.1）。
- `dx-app-3.2.1.exe` — 免安装单文件 Rust 宿主。
- `Stage15-AcceptanceReport-zh.md` — 阶段 15 中文验收报告。
- `Stage15-AcceptanceReport-en.md` — 阶段 15 英文验收报告。
- `Stage15-Evidence-and-Release.zip` — 阶段 15 证据与发布材料归档。

各资产大小与 SHA256 见正文末尾的「校验」表（由 `cargo xtask release` 在发布时自动生成）。

## 验证与发布记录

- 本版是正式版（非预发布）；发布后 GitHub Releases 的 latest 指向 `v3.2.1`。
- **图标**：`ExtractIconExW(dist/dx-app-3.2.1.exe, -1) = 1`，提取 big(32)/small(16) 像素与 ICO 帧一致（big RGB sha `8834d345…` == ico32，small `4aa6e027…` == ico16）；非提权探针在 21:43 构建 `4d6279d1` 上 ALL_OK（`WM_GETICON` small=`0x446005ed` big=`0x5cdc0c99`，RGBA 与 ICO 32/16 完全一致且 != 系统默认图标），截图标题栏/任务栏/固定按钮均为 D 图标；托盘溢出弹窗（打开「显示隐藏的图标」 (Show hidden icons)）首格显示 D 图标（证据 `tray2/02-overflow-open.png`、`crop-overflow.png`）。
- **托盘激活**：提权激活探针 **17/17**（管理员主实例 + 非管理员第二实例 `gui` 参数 → 无 UAC、窗口重新显示并前置、日志 `window shown from tray`）；最终 exe 复核完成（非提权激活探针 ALL_OK：`WM_GETICON` 小/大图标 RGBA 与 ICO 16/32 帧一致且 != 系统默认图标，第二实例 0.02 s 退出 0；托盘溢出弹窗首格为 D 图标）。
- **安装器真机升级**（`D:\DroidExtend` 3.2.0 → 3.2.1；验证沿用目录、桌面快捷方式刷新带 `gui`、图标与 3.2.1 启动）：**17/17 通过**。用发布前冻结的最终 Setup（28,328,685 B / SHA256 `f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32`）在还原为 3.2.0 的 `D:\DroidExtend` 上静默覆盖升级（`/SILENT` 不带 `/DIR`，2.91 s，退出码 0）：沿用 `D:\DroidExtend`、未新建目录；桌面快捷方式参数由空刷新为 `gui`；exe 图标资源 0→1；注册表 `DisplayVersion=3.2.1`；升级后 3.2.1 启动 9.16 s 干净退出。首轮仅去掉 `checkedonce` 未加 `UsePreviousTasks=no` 时桌面快捷方式未刷新（16/17），修复后 17/17。
- **全量镜像 e2e**：**163/163**（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22；2026-12-20 22:12:53–22:19:04，最终 exe `8789a59d…`）；**最终门禁**（fmt / clippy / tests / verify-version / EN）：**全绿**（39 suites / 1465 passed / 0 failed / 4 ignored，exit 0）；`dx-shell` 单测 **57 passed / 0 failed**（含 icon 4 个、single 6 个）。
- 回退保障：3.2.0、3.1.0、3.0.2、3.0.1、3.0.0 与 2.4.9 的安装包、分支与 tag 均未删除，可随时重装回退。

## 已知限制与未验证

- **稳定性未重跑**：按用户要求缩短测试时间，阶段 15 未重跑 40 分钟 GUI 稳定性测试；如实沿用阶段 13 的 1260 s / 2400 s（提前结束）记录，不做 PASS 声明。
- **安装目录“不知名目录”待用户确认**：3.2.0 升级复用了原安装目录 `D:\DroidExtend`，全盘扫描未发现 3.2.0 安装新建的未知目录；用户所指的“不知名目录”尚未确认，请指出具体路径。
- **3.0.2 / 3.1.0 不能程序内升级到 3.2.1**：旧版自身没有更新实现，必须手动安装一次 `DroidExtend-Setup-3.2.1.exe`；3.2.0 可在程序内「检查更新 / 下载并安装」升级到 3.2.1。
- **命名事件限于当前登录会话**：`Local\DroidExtend.Activate` 仅在当前会话有效；事件不可用时回退 `FindWindowW` 路径，该路径在“提权主实例 + 非提权第二实例”下仍会被 UIPI 拦截。
- **图标来源**：优先读取 exe 同目录的 `DroidExtend.ico`，缺失时使用 exe 内嵌 ICO；修改图标后需重新构建 exe。
- **沿用既有边界**：更新包校验依赖 GitHub API 的 `sha256` 与发布正文的「校验」表，尚无代码签名与安装回执；IE 代理不支持 PAC；测速依赖手机 `toybox nc` 且投屏中结果偏低；USB 驱动因授权不随包；安装 / 卸载虚拟显示驱动仍以隐藏 PowerShell 运行 `vdd_install.ps1` / `vdd_uninstall.ps1`；CLI 子命令日志仍为 UTC + `[INFO]`；多指触摸、锁屏/来电中断未真机验证；`STAGE` 常量仍为 7；`--no-elevate` 模式下驱动开关不可用。

## 升级与回滚

- **从 3.2.0 升级**：退出正在运行的 DroidExtend（托盘图标 → 退出），运行 `DroidExtend-Setup-3.2.1.exe` 按提示下一步，或直接在程序内「检查更新」下载安装。安装向导会检测到旧版本并默认沿用上一次的安装位置（例如 `D:\DroidExtend`，显示目录复用提示；想换位置点「浏览」）；设置、日志与用户数据默认保留。升级后桌面快捷方式默认保持勾选并刷新为带 `gui` 参数的新快捷方式。
- **从 3.0.2 / 3.1.0 升级（必须手动一次）**：退出正在运行的 DroidExtend，运行 `DroidExtend-Setup-3.2.1.exe` 按提示下一步（安装本身弹一次 UAC）；设置、日志与用户数据默认保留。**3.0.2 与 3.1.0 自身没有更新实现，不能通过程序内「检查更新」升级到 3.2.1；必须手动安装这一次。** 安装并启动 3.2.1 之后，后续版本可直接在程序内检查更新、下载并安装。
- **从 2.4.9 升级**：可在 2.4.9 程序内检查更新或手动运行 `DroidExtend-Setup-3.2.1.exe`。
- **回退**：退出 DroidExtend，运行 `DroidExtend-Setup-3.2.0.exe`（或 3.1.0/3.0.2/3.0.1/3.0.0/2.4.9）覆盖安装即可；旧安装包、分支与 tag 保留在 Releases 与 git 历史中。
- **驱动与手机端**：虚拟显示器驱动沿用既有安装，无需重装；手机端可继续使用旧 APK，或改用本版的 `DroidExtend.apk`（versionCode 81 / 3.2.1）。

---

# DroidExtend 3.2.1 — Stage 15: fix window/tray/file icons, shortcut activation from the tray and the install-directory note

This is the stable release after 3.2.0 (not a prerelease). 3.2.1 fixes three user-reported issues: (1) the missing application icon — the window, taskbar, tray and file icon now all use DroidExtend's D icon; (2) clicking the shortcut after minimizing to the tray could not bring the window back — the elevated primary instance is now woken and foregrounded from the non-elevated second instance through a named event, no longer blocked by UIPI and without a UAC prompt; (3) the install-directory note and desktop shortcut refresh — the install directory is not hard-coded; when an older version is detected the previous install folder is reused and explained in the wizard; on upgrade the desktop shortcut stays checked by default and is refreshed. Capture/encoding, touch, display topology, the protocol and the update chain are unchanged; **the 3.2.0, 3.1.0, 3.0.2, 3.0.1, 3.0.0 and 2.4.9 installers, branches and tags remain available for rollback.**

> **Important: 3.0.2 and 3.1.0 themselves have no update implementation (clicking 「检查更新」 (Check for updates) reports 「act checkUpdate 未实现」 (act checkUpdate not implemented)), so they cannot update to 3.2.1 in-app. Download and install `DroidExtend-Setup-3.2.1.exe` manually once; 3.2.0 can check for updates and install 3.2.1 in-app directly.**

## What is in this release

- **Window, tray and file icons**: the `dx-app` exe previously had no Win32 icon resource, the window set no icon (tao default `hIcon=0`) and the tray used the generic system icon (`IDI_APPLICATION`). New `rust/dx-shell/src/icon.rs` embeds `DroidExtend.ico` (7 sizes 16/24/32/48/64/128/256); `AppIcons::load` prefers `DroidExtend.ico` next to the exe and otherwise uses the embedded copy, creates the icons at `SM_CXSMICON` / `SM_CXICON` and sets `ICON_SMALL` / `ICON_BIG` with `WM_SETICON`; `TrayIcon` uses the small icon and releases it on `Drop`; new `rust/dx-app/build.rs` (pure Rust, generates a `.res` with 7 `RT_ICON` + 1 `RT_GROUP_ICON`) embeds the icon into the exe, so the file icon in Explorer is the D icon too.
- **Shortcut activation from the tray (no UAC)**: the primary instance runs elevated (one UAC self-elevation at startup); after hiding to the tray, the non-elevated second instance started from the shortcut used `ShowWindow` to show the primary window across processes — blocked by UIPI (`ShowWindow` returns 0, `GetLastError=5`), the window stayed hidden and the second instance exited silently. Now `rust/dx-shell/src/single.rs` adds the named auto-reset event `Local\DroidExtend.Activate`: the second instance calls `AllowSetForegroundWindow(ASFW_ANY)` and `SetEvent`, then exits 0 (no elevation, no UAC); a listener thread in the primary instance waits on the event and posts `ShellUserEvent::Activate` to the event loop, and `gui.rs` calls `show_window` (`SW_RESTORE` if minimized, otherwise `SW_SHOW` + `SetForegroundWindow`; debug log line `window shown from tray`); when the event is unavailable it falls back to the old `FindWindowW` path.
- **Install-directory note and desktop shortcut refresh**: the install directory is not hard-coded — the ISS default is `{localappdata}\Programs\{AppName}`, and `UsePreviousAppDir=yes` reuses the previous install folder recorded in the registry (Windows 「应用和功能」 (Apps & features)) when an older version is detected, so upgrading from 3.2.0 reuses your existing folder (for example `D:\DroidExtend`). When the old folder is reused the installer wizard now shows on the directory page: 「检测到已安装的旧版本，默认沿用上一次的安装位置（记录在 Windows 的「应用和功能」里，不是写死的路径）。想装到别处请点「浏览」。」 (An older version was found, so its previous install folder is reused by default (the path is recorded in Windows "Apps & features", not hard-coded). Click Browse to install somewhere else.). In addition `[Tasks] desktopicon` dropped `checkedonce` and `[Setup]` sets `UsePreviousTasks=no` (no longer inheriting the old task selection), so on upgrade the desktop shortcut stays checked by default and is refreshed with the `gui` parameter (previously the task was unchecked on upgrade and the old desktop shortcut went stale).
- **Version**: 3.2.1 / versionCode 81 (`APP_DATE=2026-12-20`); `STAGE` remains the historical value 7; one UAC, no PowerShell/cmd window and the two log levels are unchanged.
- **Artifacts**: `dx-app-3.2.1.exe` 5,522,944 B / SHA256 `8789a59d3da8eb8241907a6133ac83aa51660f146a91d310ee5b556520a3c407` (includes the 3.2.1 changelog resources); `DroidExtend.apk` 157,987 B / SHA256 `cc5756684c433009cc57429a97f1c9072e6d594ce3646cefc7733d6b52ccc45d` (versionCode 81 / versionName 3.2.1; Android side version bump only); `DroidExtend.ico` 27,428 B / SHA256 `1A257BEC557661FA70CE96C0D039767A032F9F1B11BC00A3690871A2E3891D8F`. Sizes and SHA256 of `DroidExtend-Setup-3.2.1.exe`, this release note, the Stage15 reports and the evidence ZIP are authoritative in the 「校验」 (checksums) table that `cargo xtask release` appends to the end of the body at publication.
- **Compatibility**: all old `settings.json` keys are kept; the protocol, 28 actions, log file location and rotation (2 MB → `.1`) are unchanged; APK versionCode 81 can be installed over older APKs.

## Changes since 3.2.0

- New `rust/dx-shell/src/icon.rs`: `include_bytes!("../../../DroidExtend.ico")`, `parse_ico` / `pick_entry`, `AppIcons::load` / `apply(hwnd)`, `TrayIcon::load`; falls back to the generic system icon only on failure.
- New `rust/dx-app/build.rs`: pure Rust generates a `.res` from `DroidExtend.ico` (7 `RT_ICON` + 1 `RT_GROUP_ICON`) embedded via `cargo:rustc-link-arg-bin=dx-app`.
- `rust/dx-shell/src/{tray.rs,gui.rs,lib.rs}`: `tray.rs` drops `IDI_APPLICATION` / `LoadIconW` in favour of `TrayIcon`; `gui.rs` calls `AppIcons::apply(hwnd)` after window creation and handles `ShellUserEvent::Activate`; `lib.rs` exports the `icon` module.
- `rust/dx-shell/src/single.rs` and `rust/dx-app/src/cli/gui.rs`: new `Local\DroidExtend.Activate` event, `ActivateSignal`, `activate_existing` / `signal_existing_with_retry`, `instance_name()`; `gui_launch_gate` activates through the event; test hooks `DX_INSTANCE_SUFFIX` (single-instance mutex / event name suffix) and `DX_TEST_AUTO_QUIT_MS` (automatic graceful exit, tests only).
- `tools/installer/DroidExtend.iss`: top comment explains the directory policy; `[CustomMessages]` adds `cn.SelectDirReuse` / `en.SelectDirReuse` shown by `InitializeWizard` when the old folder is reused; `[Tasks] desktopicon` drops `checkedonce`; `[Setup] UsePreviousTasks=no` (no longer inherits the old task selection); desktop shortcut parameters `gui`, icon `{app}\DroidExtend.ico`.
- Version literals and changelogs: `rust/Cargo.toml` (3.2.1), `rust/Cargo.lock`, `android/AndroidManifest.xml` (versionCode 81 / versionName 3.2.1), `rust/dx-core/src/version.rs`, `rust/dx-core/tests/stage1_contract.rs`, `rust/dx-device/src/apk/tests.rs`, `rust/dx-device/tests/stage2_contract.rs`, `rust/dx-app/assets/{changelog_zh.txt,changelog_en.txt}` (v3.2.1 entries).
- Fixes: the `dx-app` exe had no icon resource, the window had no icon and the tray used the generic system icon; clicking the shortcut after hiding to the tray could not show the elevated primary window (UIPI blocked `ShowWindow`); on upgrade the desktop shortcut task was unchecked, leaving a stale shortcut.

## Assets

- `DroidExtend-Setup-3.2.1.exe` — Windows installer (recommended; Inno Setup; installs as `DroidExtend.exe`; the install itself still shows one UAC prompt).
- `DroidExtend.apk` — phone-side APK (versionCode 81 / versionName 3.2.1).
- `dx-app-3.2.1.exe` — portable single-file Rust host.
- `Stage15-AcceptanceReport-zh.md` — Stage 15 acceptance report (Chinese).
- `Stage15-AcceptanceReport-en.md` — Stage 15 acceptance report (English).
- `Stage15-Evidence-and-Release.zip` — Stage 15 evidence and release archive.

Sizes and SHA256 of every asset are in the 「校验」 (checksums) table at the end of the release body (generated automatically by `cargo xtask release` at publication).

## Verification and release record

- This is a stable release (not a prerelease); after publication GitHub Releases `latest` points to `v3.2.1`.
- **Icons**: `ExtractIconExW(dist/dx-app-3.2.1.exe, -1) = 1`; the extracted big(32)/small(16) pixels match the ICO frames (big RGB sha `8834d345…` == ico32, small `4aa6e027…` == ico16); the non-elevated probe on the 21:43 build `4d6279d1` returned ALL_OK (`WM_GETICON` small=`0x446005ed` big=`0x5cdc0c99`, RGBA identical to ICO 32/16 and != system default), screenshots show the D icon in the title bar / taskbar / pinned button; the tray overflow popup (opened via 「显示隐藏的图标」 (Show hidden icons)) shows the D icon in its first cell (evidence `tray2/02-overflow-open.png`, `crop-overflow.png`).
- **Tray activation**: the elevated activation probe is **17/17** (elevated primary instance + non-elevated second instance with the `gui` argument → no UAC, window shown and foregrounded, log line `window shown from tray`); the final-exe re-check is done (non-elevated activation probe ALL_OK: `WM_GETICON` small/big RGBA match the ICO 16/32 frames and differ from the system default icon, second instance exits 0 in 0.02 s; tray overflow popup first cell shows the D icon).
- **Real installer upgrade** (`D:\DroidExtend` 3.2.0 → 3.2.1; verifying the reused folder, desktop shortcut refresh with `gui`, the icon and 3.2.1 launch): **passed 17/17**. The frozen final Setup (28,328,685 B / SHA256 `f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32`) silently overwrote a restored 3.2.0 `D:\DroidExtend` (`/SILENT` without `/DIR`, 2.91 s, exit code 0): `D:\DroidExtend` was reused and no new directory was created; the desktop shortcut parameters changed from empty to `gui`; the exe icon resource went 0→1; registry `DisplayVersion=3.2.1`; the upgraded 3.2.1 launched and exited cleanly in 9.16 s. The first pass without `UsePreviousTasks=no` did not refresh the desktop shortcut (16/17); after the fix it passed 17/17.
- **Full mirror e2e**: **163/163** (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; 2026-12-20 22:12:53–22:19:04, final exe `8789a59d…`); **final gates** (fmt / clippy / tests / verify-version / EN): **all green** (39 suites / 1465 passed / 0 failed / 4 ignored, exit 0); `dx-shell` unit tests **57 passed / 0 failed** (including 4 icon tests and 6 single-instance tests).
- Rollback guarantee: the 3.2.0, 3.1.0, 3.0.2, 3.0.1, 3.0.0 and 2.4.9 installers, branches and tags are not deleted and can be reinstalled at any time.

## Known limitations and unverified items

- **Stability not rerun**: testing time was shortened at the user's request, so the 40-minute GUI stability run was not repeated in Stage 15; Stage 13's 1260 s / 2400 s (early-ended) record stands honestly, with no PASS claim.
- **The "unfamiliar directory" for the install path is unconfirmed**: the 3.2.0 upgrade reused the existing `D:\DroidExtend` folder and a full disk scan found no new unknown directory created by the 3.2.0 install; the directory the user referred to is not yet confirmed — please point out the exact path.
- **3.0.2 / 3.1.0 cannot update to 3.2.1 in-app**: those versions have no update implementation and require one manual install of `DroidExtend-Setup-3.2.1.exe`; 3.2.0 can update to 3.2.1 through 「检查更新 / 下载并安装」 (Check for updates / Download and install).
- **The named event is limited to the current logon session**: `Local\DroidExtend.Activate` is valid only in the current session; when the event is unavailable the code falls back to `FindWindowW`, which is still blocked by UIPI when the primary instance is elevated and the second is not.
- **Icon source**: `DroidExtend.ico` next to the exe is preferred, with the embedded ICO as fallback; rebuild the exe after changing the icon.
- **Existing boundaries unchanged**: update package verification relies on the GitHub API `sha256` and the release body's 「校验」 table, with no code signing or install receipt yet; IE proxy does not support PAC; the speed test needs `toybox nc` on the phone and reads low while casting; the USB driver is not bundled for licensing reasons; the virtual display driver install/uninstall still runs `vdd_install.ps1` / `vdd_uninstall.ps1` through a hidden PowerShell; CLI subcommand logs stay UTC + `[INFO]`; multi-touch and lock-screen/incoming-call interruption are not verified on a real device; the `STAGE` constant remains 7; the driver toggle is unavailable in `--no-elevate` mode.

## Upgrading and rolling back

- **From 3.2.0**: quit DroidExtend (tray icon → 「退出」 (Quit)), run `DroidExtend-Setup-3.2.1.exe` and follow the wizard, or use 「检查更新」 (Check for updates) in-app. The wizard detects the older version and reuses the previous install folder by default (for example `D:\DroidExtend`, showing the reuse note; click 「浏览」 (Browse) to change it); settings, logs and user data are kept. After the upgrade the desktop shortcut stays checked by default and is refreshed with the `gui` parameter.
- **From 3.0.2 / 3.1.0 (manual once)**: quit DroidExtend, run `DroidExtend-Setup-3.2.1.exe` and follow the wizard (the install shows one UAC prompt); settings, logs and user data are kept. **3.0.2 and 3.1.0 themselves have no update implementation and cannot update to 3.2.1 through 「检查更新」 (Check for updates); this manual install is required once.** After installing and starting 3.2.1, later versions can be checked, downloaded and installed in-app.
- **From 2.4.9**: check for updates inside 2.4.9 or run `DroidExtend-Setup-3.2.1.exe` manually.
- **Rollback**: quit DroidExtend and run `DroidExtend-Setup-3.2.0.exe` (or 3.1.0/3.0.2/3.0.1/3.0.0/2.4.9) to overwrite-install; old installers, branches and tags remain in Releases and git history.
- **Driver and phone side**: the virtual display driver keeps its existing install and needs no reinstall; the phone can keep using the old APK or switch to this release's `DroidExtend.apk` (versionCode 81 / 3.2.1).
