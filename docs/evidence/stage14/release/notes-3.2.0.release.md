# DroidExtend 3.2.0 — 阶段 14：程序内更新、数据线测速、光标绘制检测与 USB 驱动安装

这是 3.1.0 之后的正式版（非预发布）。3.2.0 补齐了 3.0–3.1 中仍返回「未实现」的 5 个界面入口——程序内更新链（检查更新、安装更新）与三个设备诊断工具（数据线测速、光标绘制检测、USB 驱动安装），行为对齐 2.4.9。采集/编码、触摸、显示拓扑与协议均未改动；**3.1.0、3.0.2、3.0.1、3.0.0 与 2.4.9 的安装包、分支与 tag 仍保留，可随时回退。**

> **重要：3.0.2 与 3.1.0 本身没有更新实现（点「检查更新」会报「act checkUpdate 未实现」），无法通过程序内更新升级到 3.2.0。请先手动下载并安装一次 `DroidExtend-Setup-3.2.0.exe`；安装好 3.2.0 之后，后续版本才能直接在程序内检查更新、下载并安装。**

## 这个版本包含什么

- **程序内更新：检查更新 / 下载并安装**：`rust/dx-update` 从脚手架变为完整实现——查询 GitHub Releases（可选是否包含测试版）、比较版本、下载安装包并校验大小 / SHA-256 / PE 文件头；`.part` 临时文件落盘后原子改名，256 KB 进度块、可取消、200 MB 上限；支持手动跟随重定向并逐跳校验域名白名单；代理顺序为环境变量 > IE 系统代理（`WinHttpGetIEProxyConfigForCurrentUser`，**不支持 PAC**）> 直连。安装交接写 `apply_update.ps1` 隐藏运行：等待当前进程退出（≤180 秒）→ 静默 `/SILENT /NORESTART /DIR=<安装目录>` → 重新启动新版本 → 清理安装包/脚本并写 `apply_update.log`；更新退出跳过虚拟屏驱动节点禁用（保留显示与 adb 清理）。
- **自动检查与界面**：GUI 启动约 3 秒后，按 `settings.check_updates`（且条款已接受）自动检查一次；发现新版发托盘通知，未投屏且尚未提示过时弹窗一次。手动检查、下载进度、取消、失败重试与原 `app.js` 界面及 `updMsg`（`latest` / `error`）对接；缺少安装包时会打开下载页。`dx-shell` 新增 `wants_quit` 桥接，每 50 ms 轮询后正常退出。
- **数据线测速（`linkspeed`，约 6 秒）**：通过 `adb reverse tcp:27199` 让手机执行 `toybox nc 127.0.0.1 27199 | wc -c` 回传实际收到的字节数，主机向 `127.0.0.1:27199` 发送 64 KB `0x5a` 块直到 6 秒或 256 MB；输出「链路实测: 93.24 MB/s = 745.9 Mbps（手机收到 256.0 MB / 2.7s）」与「链路 745.9 Mbps（USB 3.x 级别）→ 建议码率上限不超过 559 Mbps」（UI 探针；独立测速探针实测 505.4 Mbps → 379 Mbps）。建议码率上限 `cap = max(2, floor(Mbps × 0.75))`；当前码率上限更高时自动下调、保存并记录「当前码率上限高于链路可承载，已自动下调到 N Mbps」。投屏时提示结果会偏低。
- **光标绘制检测（`cursorCheck`）**：读取 15 个系统光标（`LoadCursorW` / `GetIconInfo` / `GetDIBits` / `GetBitmapBits`），按 2.4.9 算法判定 KEEP / FIXED / DROP（底板 0.45 / 0.85、opaque 200 等阈值），在 `<数据目录>/diagnostics/` 生成 `cursor-report-YYYYMMDD-HHMMSS.zip`（45 个形状文件 + CRLF 的 `report.txt` + `profile.json` + 最近 400 行 `log.txt`），并打开所在目录以便发给开发者。
- **USB 驱动安装（`installUsbDriver`）**：随包存在 `<程序目录>/tools/usb_driver/android_winusb.inf` 时隐藏调用 `pnputil /add-driver <inf> /install`；本程序因授权原因未随包提供该驱动，会提示「本程序没有随包提供 USB 驱动（授权原因），请从这里下载安装：https://developer.android.com/studio/run/win-usb」与「先试试这个：手机下拉通知栏，把「USB 用途」改成「传输文件 / MTP」…」，并打开官方下载页。
- **版本号**：3.2.0 / versionCode 80（`APP_DATE=2026-12-20`）；`STAGE` 仍为历史值 7；一次 UAC、无 PowerShell/cmd 窗口和两档日志保持不变。
- **产物**：`dx-app-3.2.0.exe` 5,450,240 B / SHA256 `d8b829f3b6cc9d04b792749fe925ccccb63d947eca0037d23fcdaf0a13b002fb`（含 3.2.0 changelog 与 manual 更新）；`DroidExtend.apk` 157,987 B / SHA256 `37064405f83ad24059123363f6b09f6969de5fb9cd904ce514d164ec344fab96`（versionCode 80 / versionName 3.2.0；Android 侧仅版本号变化）。
- **兼容性**：`settings.json` 旧键全部保留；协议、28 个 action、日志文件位置与轮转（2 MB → `.1`）不变；APK versionCode 80 可覆盖安装旧版 APK。

## 相对 3.1.0 的改动

- `rust/dx-update` 从脚手架补齐为完整更新器：WinHTTP FFI、手动重定向与域名白名单、GitHub Releases 校验和解析、SHA-256 / 大小 / MZ / PE 头校验、`.part` 原子落盘、256 KB 进度与取消、200 MB 上限、`update_dir`、`run_installer` / `apply_update.ps1` 交接。
- `rust/dx-app/src/cli/tools.rs` 与 `gui.rs`：补齐 `checkUpdate`、`installUpdate`、`linkspeed`、`cursorCheck`、`installUsbDriver` 五个 act，以及自动检查、安装状态机、投屏中测速提示、码率自动下调、光标 zip 报告与 USB 驱动提示。
- `rust/dx-shell/src/{bridge.rs,gui.rs,web/app.js}`：`HostBackend` 新增 `wants_quit` 默认方法，宿主每 50 ms 轮询并走 `begin_shutdown(Quit)`；安装状态机与旧界面 / `updMsg` 对接。
- `rust/dx-app/assets/{changelog,manual}_{zh,en}.txt` 更新到 3.2.0（新增 3.2.0 条目与程序内更新、测速、光标检测、USB 驱动说明）；`tools/installer/DroidExtend.iss` 仅版本号变化；Android 侧仅 versionCode / versionName 变化。
- 修复：使用 Winsock 前必须先 `WSAStartup`（否则测速不可用）。
- `dx-app-3.2.0.exe` 由 3.1.0 的 4.90 MB 增至 5.45 MB（新增更新器与三个诊断工具）。

## 资产

- `DroidExtend-Setup-3.2.0.exe` — Windows 安装程序（推荐；Inno Setup；安装后为 `DroidExtend.exe`；安装本身仍会弹一次 UAC）。
- `DroidExtend.apk` — 手机端 APK（versionCode 80 / versionName 3.2.0）。
- `dx-app-3.2.0.exe` — 免安装单文件 Rust 宿主。
- `Stage14-AcceptanceReport-zh.md` — 阶段 14 中文验收报告。
- `Stage14-AcceptanceReport-en.md` — 阶段 14 英文验收报告。
- `Stage14-Evidence-and-Release.zip` — 阶段 14 证据与发布材料归档。

各资产大小与 SHA256 见正文末尾的「校验」表（由 `cargo xtask release` 在发布时自动生成）。

## 验证与发布记录

- 本版是正式版（非预发布）；发布后 GitHub Releases 的 latest 指向 `v3.2.0`。
- **最终门禁**（`docs/evidence/stage14/gates-final/`）：`cargo fmt --all -- --check`、`cargo clippy --offline --workspace --all-targets -- -D warnings`、`cargo test --offline --workspace` **39 suites / 1458 passed / 0 failed / 4 ignored**、`cargo xtask verify-version`（3.2.0，versionCode 80）与 `DX_SYSTEM_LANG=en` 全量测试均通过；`xtask check` 未在最终轮重跑（首轮 1 项失败为 xtask TMP 隔离目录完整性级别导致更新安装测试挂起，属环境限制，非产品缺陷）。
- **GUI 自动化探针**（`probe_ui_actions_final`）**19/19**：自动检查与手动检查、光标 zip（15 光标 / 47 条目 / 45 shapes）、USB 驱动文案与 URL（并关闭打开的 Edge 窗口）、linkspeed 实测 93.24 MB/s = 745.9 Mbps → 559 Mbps 并自动下调、优雅退出 0.4 s。
- **测速探针**（`probe_linkspeed_final`）**8/8**：63.18 MB/s = 505.4 Mbps → 379 Mbps 并自动下调（仅 1 条日志）。
- **全量镜像 e2e**：最终 exe 上 **163/163**（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22）。真实更新链：3.0.9 测试构建（当前 3.2.0 源码仅改版本号）→ 已发布 3.1.0 实测 **27/28**（唯一失败项为 3.1.0 旧构建无自动检查日志，属预期）；发布后补测 3.0.9→3.2.0。
- 回退保障：3.1.0、3.0.2、3.0.1、3.0.0 与 2.4.9 的安装包、分支与 tag 均未删除，可随时重装回退。

## 已知限制与未验证

- **3.0.2 / 3.1.0 不能程序内升级到 3.2.0**：旧版自身没有更新实现，必须手动安装一次 `DroidExtend-Setup-3.2.0.exe`；3.2.0 安装完成并启动后，程序内「检查更新 / 下载并安装」才可用。
- **更新包校验来源**：依赖 GitHub API 的 `sha256` 与发布正文的「校验」表；尚未实现代码签名与安装回执（ADR-008 仍为后续）。
- **IE 代理不支持 PAC**：自动代理脚本（PAC）不生效；代理顺序为环境变量 > IE 系统代理 > 直连。
- **测速依赖 `toybox nc`**：手机缺少 `toybox nc` 时无法测速；投屏中测速结果会偏低。
- **USB 驱动因授权不随包**：随包安装路径仅对带 `<程序目录>/tools/usb_driver/android_winusb.inf` 的构建生效；本版会打开官方下载页并提示先把「USB 用途」改成「传输文件 / MTP」。
- **更新退出行为**：更新退出跳过虚拟屏驱动节点禁用（保留显示与 adb 清理）。
- **隐藏的 PowerShell**：安装 / 卸载虚拟显示驱动仍在管理员进程内以 `CREATE_NO_WINDOW` 隐藏运行 `vdd_install.ps1` / `vdd_uninstall.ps1`；PowerShell 损坏时管理员可手动运行 `tools\vdd_install_cmd.bat`（1.8.7 的备用路径仍保留）。
- **沿用既有边界**：CLI 子命令日志仍为 UTC + `[INFO]`（3.1.1 候选）；多指触摸、锁屏/来电中断未真机验证；Win32 `SendInput` 拒绝/吞掉分支仅源码与单测；`STAGE` 常量仍为 7；本地时间换算使用当前时区规则（历史时刻跨 DST 边界可能偏差 1 小时）；`--no-elevate` 模式下驱动开关不可用。

## 升级与回滚

- **从 3.0.2 / 3.1.0 升级（必须手动一次）**：退出正在运行的 DroidExtend（托盘图标 → 退出），运行 `DroidExtend-Setup-3.2.0.exe` 按提示下一步（安装本身弹一次 UAC）；设置、日志与用户数据默认保留。**3.0.2 与 3.1.0 自身没有更新实现，不能通过程序内「检查更新」升级到 3.2.0；必须手动安装这一次。** 安装并启动 3.2.0 之后，后续版本可直接在程序内检查更新、下载并安装；每次启动仍只会请求一次管理员权限（3.1.0 起的行为）。
- **从 2.4.9 升级**：可在 2.4.9 程序内检查更新（3.0.2 起已修复 `/DIR=D:` 报错）或手动运行 `DroidExtend-Setup-3.2.0.exe`。
- **回退**：退出 DroidExtend，运行 `DroidExtend-Setup-3.1.0.exe`（或 3.0.2/3.0.1/3.0.0/2.4.9）覆盖安装即可；旧安装包、分支与 tag 保留在 Releases 与 git 历史中。
- **驱动与手机端**：虚拟显示器驱动沿用既有安装，无需重装；手机端可继续使用旧 APK，或改用本版的 `DroidExtend.apk`（versionCode 80 / 3.2.0）。

---

# DroidExtend 3.2.0 — Stage 14: in-app updates, cable speed test, cursor drawing check and USB driver install

This is the stable release after 3.1.0 (not a prerelease). 3.2.0 fills in the five UI entry points that still returned "not implemented" in 3.0–3.1 — the in-app update chain (check for updates, download and install) and three device diagnostic tools (cable speed test, cursor drawing check, USB driver install) — with behaviour aligned to 2.4.9. Capture/encoding, touch, display topology and the protocol are unchanged; **the 3.1.0, 3.0.2, 3.0.1, 3.0.0 and 2.4.9 installers, branches and tags remain available for rollback.**

> **Important: 3.0.2 and 3.1.0 have no update implementation of their own (clicking "Check for updates" reports 「act checkUpdate 未实现」), so they cannot upgrade to 3.2.0 through the in-app updater. Download and install `DroidExtend-Setup-3.2.0.exe` manually once; only after 3.2.0 is installed can later versions be checked, downloaded and installed directly from inside the program.**

## What is in this release

- **In-app updates: check for updates / download and install**: `rust/dx-update` goes from a skeleton to a full implementation — queries GitHub Releases (prereleases optional), compares versions, downloads the installer and verifies size / SHA-256 / PE header; the `.part` temporary file is atomically renamed, with 256 KB progress chunks, cancellation and a 200 MB cap; redirects are followed manually with the host allow-list checked per hop; proxy order is environment variables > IE system proxy (`WinHttpGetIEProxyConfigForCurrentUser`, **PAC not supported**) > direct. The install handoff writes `apply_update.ps1` and runs it hidden: waits for the current process to exit (≤180 s) → runs the installer silently with `/SILENT /NORESTART /DIR=<install dir>` → relaunches the new version → removes the installer/script and writes `apply_update.log`; an update exit skips disabling the virtual-display driver node (keeping display and adb cleanup).
- **Automatic check and UI**: about 3 seconds after GUI startup, one check runs when `settings.check_updates` is on (and the terms are accepted); a newer version sends a tray notification and, when not casting and not offered before, shows a dialog once. Manual checks, download progress, cancellation and retry plug into the old `app.js` UI and `updMsg` (`latest` / `error`); when the installer is missing, the download page is opened. `dx-shell` gains the `wants_quit` bridge and polls every 50 ms before a normal exit.
- **Cable speed test (`linkspeed`, about 6 seconds)**: `adb reverse tcp:27199` lets the phone run `toybox nc 127.0.0.1 27199 | wc -c` to report the bytes it actually received, while the host sends 64 KB `0x5a` blocks to `127.0.0.1:27199` until 6 seconds or 256 MB; it prints 「链路实测: 93.24 MB/s = 745.9 Mbps（手机收到 256.0 MB / 2.7s）」 and 「链路 745.9 Mbps（USB 3.x 级别）→ 建议码率上限不超过 559 Mbps」 (UI probe; the standalone speed probe measured 505.4 Mbps → 379 Mbps). The suggested bitrate cap is `cap = max(2, floor(Mbps × 0.75))`; when the current cap is higher it is lowered automatically, saved and logged as 「当前码率上限高于链路可承载，已自动下调到 N Mbps」. While casting, a hint says the result will be lower.
- **Cursor drawing check (`cursorCheck`)**: reads 15 system cursors (`LoadCursorW` / `GetIconInfo` / `GetDIBits` / `GetBitmapBits`) and classifies KEEP / FIXED / DROP with the 2.4.9 algorithm (base-plate 0.45 / 0.85, opaque 200, etc.); creates `<data dir>/diagnostics/cursor-report-YYYYMMDD-HHMMSS.zip` (45 shape files + CRLF `report.txt` + `profile.json` + the last 400 log lines as `log.txt`) and opens the directory so it can be sent to the developer.
- **USB driver install (`installUsbDriver`)**: when `<program dir>/tools/usb_driver/android_winusb.inf` is bundled, it calls `pnputil /add-driver <inf> /install` hidden; this program does not bundle the driver for licensing reasons, so it shows 「本程序没有随包提供 USB 驱动（授权原因），请从这里下载安装：https://developer.android.com/studio/run/win-usb」 and 「先试试这个：手机下拉通知栏，把「USB 用途」改成「传输文件 / MTP」…」 and opens the official download page.
- **Version**: 3.2.0 / versionCode 80 (`APP_DATE=2026-12-20`); `STAGE` remains the historical value 7; one UAC prompt, no PowerShell/cmd windows and the two log modes are unchanged.
- **Artifacts**: `dx-app-3.2.0.exe` 5,450,240 B / SHA256 `d8b829f3b6cc9d04b792749fe925ccccb63d947eca0037d23fcdaf0a13b002fb` (includes the 3.2.0 changelog and manual updates); `DroidExtend.apk` 157,987 B / SHA256 `37064405f83ad24059123363f6b09f6969de5fb9cd904ce514d164ec344fab96` (versionCode 80 / versionName 3.2.0; Android side version bump only).
- **Compatibility**: all existing `settings.json` keys are kept; the protocol, 28 actions, log file location and rotation (2 MB → `.1`) are unchanged; APK versionCode 80 can overwrite-install older APKs.

## Changes since 3.1.0

- `rust/dx-update` is completed from a skeleton into a full updater: WinHTTP FFI, manual redirects and host allow-list, GitHub Releases checksum parsing, SHA-256 / size / MZ / PE-header checks, atomic `.part` writes, 256 KB progress and cancellation, the 200 MB cap, `update_dir`, and the `run_installer` / `apply_update.ps1` handoff.
- `rust/dx-app/src/cli/tools.rs` and `gui.rs`: all five acts, `checkUpdate`, `installUpdate`, `linkspeed`, `cursorCheck` and `installUsbDriver`, plus the automatic check, install state machine, casting hint for the speed test, automatic bitrate downgrade, cursor zip report and USB driver hint.
- `rust/dx-shell/src/{bridge.rs,gui.rs,web/app.js}`: `HostBackend` gains a default `wants_quit` method, the host polls every 50 ms and takes `begin_shutdown(Quit)`; the install state machine connects to the old UI / `updMsg`.
- `rust/dx-app/assets/{changelog,manual}_{zh,en}.txt` updated to 3.2.0 (new 3.2.0 entry and in-app update / speed / cursor / USB driver notes); `tools/installer/DroidExtend.iss` only changes the version; the Android side only changes versionCode / versionName.
- Fix: Winsock now calls `WSAStartup` first (without it the speed test is unusable).
- `dx-app-3.2.0.exe` grows from 4.90 MB in 3.1.0 to 5.45 MB (the updater and three diagnostic tools).

## Assets

- `DroidExtend-Setup-3.2.0.exe` — Windows installer (recommended; Inno Setup; installs `DroidExtend.exe`; installation itself still shows one UAC prompt).
- `DroidExtend.apk` — phone APK (versionCode 80 / versionName 3.2.0).
- `dx-app-3.2.0.exe` — portable single-file Rust host.
- `Stage14-AcceptanceReport-zh.md` — Stage 14 acceptance report (Chinese).
- `Stage14-AcceptanceReport-en.md` — Stage 14 acceptance report (English).
- `Stage14-Evidence-and-Release.zip` — Stage 14 evidence and release archive.

Sizes and SHA256 of every asset are in the 「校验」 table at the end of the release body (generated automatically by `cargo xtask release`).

## Verification and release record

- This is a stable release (not a prerelease); after publication GitHub Releases `latest` points to `v3.2.0`.
- **Final gates** (`docs/evidence/stage14/gates-final/`): `cargo fmt --all -- --check`, `cargo clippy --offline --workspace --all-targets -- -D warnings`, `cargo test --offline --workspace` **39 suites / 1458 passed / 0 failed / 4 ignored**, `cargo xtask verify-version` (3.2.0, versionCode 80) and the full `DX_SYSTEM_LANG=en` run all pass; `xtask check` was not re-run in the final round (its first-round single failure was the update-install test hanging inside the xtask TMP-isolation directory due to its integrity level, an environment limit, not a product defect).
- **GUI automation probe** (`probe_ui_actions_final`) **19/19**: automatic and manual checks, cursor zip (15 cursors / 47 entries / 45 shapes), USB driver wording and URL (with the opened Edge window closed), linkspeed 93.24 MB/s = 745.9 Mbps → 559 Mbps with automatic downgrade, graceful quit in 0.4 s.
- **Speed probe** (`probe_linkspeed_final`) **8/8**: 63.18 MB/s = 505.4 Mbps → 379 Mbps with automatic downgrade (a single log line).
- **Full mirror e2e**: **163/163** on the final exe (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22). Real update chain: 3.0.9 test build (current 3.2.0 source with the version number changed only) → published 3.1.0 measured **27/28** (the only failure being the expected lack of an auto-check log in the old 3.1.0 build); 3.0.9→3.2.0 to be run after publication.
- Rollback guarantee: the 3.1.0, 3.0.2, 3.0.1, 3.0.0 and 2.4.9 installers, branches and tags are kept; reinstall any of them to roll back.

## Known limitations and unverified items

- **3.0.2 / 3.1.0 cannot update to 3.2.0 in-app**: the old versions have no update implementation, so `DroidExtend-Setup-3.2.0.exe` must be installed manually once; only after 3.2.0 is installed and running do 「检查更新 / 下载并安装」 work.
- **Where update checksums come from**: the GitHub API `sha256` and the release body's 「校验」 table; code signing and install receipts are not implemented (ADR-008 remains future work).
- **IE proxy does not support PAC**: automatic proxy scripts (PAC) are ignored; the proxy order is environment variables > IE system proxy > direct.
- **Speed test requires `toybox nc`**: without `toybox nc` on the phone the test cannot run; while casting the measured result is lower.
- **USB driver not bundled for licensing reasons**: the bundled-install path only applies to builds that include `<program dir>/tools/usb_driver/android_winusb.inf`; this release opens the official download page and suggests switching 「USB 用途」 to 「传输文件 / MTP」 first.
- **Update exit behaviour**: an update exit skips disabling the virtual-display driver node (keeping display and adb cleanup).
- **Hidden PowerShell**: installing / uninstalling the virtual display driver still runs `vdd_install.ps1` / `vdd_uninstall.ps1` hidden with `CREATE_NO_WINDOW` inside the elevated process; if PowerShell is broken, an administrator can run `tools\vdd_install_cmd.bat` manually (the 1.8.7 fallback path is kept).
- **Existing boundaries**: CLI subcommand logs still use UTC + `[INFO]` (a 3.1.1 candidate); multi-finger touch and lock screen / incoming-call interruption are not verified on a real device; the Win32 `SendInput` rejected/swallowed branches are covered only by source review and unit tests; `STAGE` remains 7; local-time conversion uses current time-zone rules (historical timestamps across a DST boundary may be off by 1 hour); driver toggles are unavailable under `--no-elevate`.

## Upgrading and rolling back

- **From 3.0.2 / 3.1.0 (manual once)**: quit DroidExtend (tray icon → Quit), run `DroidExtend-Setup-3.2.0.exe` and click through (installation shows one UAC prompt); settings, logs and user data are kept by default. **3.0.2 and 3.1.0 have no update implementation of their own and cannot upgrade to 3.2.0 through 「检查更新」; this one manual installation is required.** After 3.2.0 is installed and running, later versions can be checked, downloaded and installed directly from inside the program; each launch still requests administrator rights only once (behaviour since 3.1.0).
- **From 2.4.9**: use the in-app update check in 2.4.9 (the `/DIR=D:\` error is fixed since 3.0.2) or run `DroidExtend-Setup-3.2.0.exe` manually.
- **Rollback**: quit DroidExtend and run `DroidExtend-Setup-3.1.0.exe` (or 3.0.2/3.0.1/3.0.0/2.4.9) to overwrite-install; old installers, branches and tags stay in Releases and git history.
- **Driver and phone**: the virtual display driver is reused and needs no reinstall; the phone can keep the old APK or switch to this release's `DroidExtend.apk` (versionCode 80 / 3.2.0).
