# DroidExtend 3.2.2 — 阶段 16：修复跨重启后虚拟屏无法启用与错误信息

这是 3.2.1 之后的正式版（非预发布）。3.2.2 修复跨重启后虚拟屏无法启用与错误信息：① 跨重启被禁用的虚拟屏节点无法启用；② 驱动错误乱码且只剩「Microsoft PnP 工具」；③ 错误信息只剩「设备节点存在，但屏幕未激活」。其余功能、采集/编码、触摸、显示拓扑、协议与更新链均与 3.2.1 相同；**3.2.1、3.2.0、3.1.0、3.0.2、3.0.1、3.0.0 与 2.4.9 的安装包、分支与 tag 仍保留，可随时回退。**

## 修复了什么

- **跨重启被禁用的虚拟屏节点现在能自动/手动启用**：前一晚「退出时彻底关闭虚拟屏」（`vdd_off_mode=deep`）会让 `ROOT\DISPLAY\0001` 跨重启被禁用；以前 `pnputil /enable-device` 返回 1167「设备没有连接」，开机自动投屏/重试失败。现在 `pnputil` 失败时自动经隐藏 PowerShell 的 `Enable-PnpDevice` 回退启用（重启同理），两边都失败时错误同时保留两侧详情。
- **驱动错误不再乱码，也不再只剩「Microsoft PnP 工具」**：`pnputil` 输出按系统 OEM 代码页（GBK/936）解码（`GetOEMCP` + `MultiByteToWideChar`），并去掉「Microsoft PnP 工具」标题行；GUI 日志合并全部非空行输出完整原因。
- **错误信息给出完整原因**：拓展屏失败时把 `ensure_on` 的完整错误（「自动启用虚拟屏失败：…」）拼进错误信息，不再只有「设备节点存在，但屏幕未激活」；驱动安装/卸载/彻底关闭/禁用节点失败日志输出完整原因。

> **重要：3.2.1 可以直接在程序内「检查更新」下载并安装 3.2.2；3.0.2 及更早版本没有更新实现（点「检查更新」会报「act checkUpdate 未实现」），需要手动下载并安装一次 `DroidExtend-Setup-3.2.2.exe`。**

## 这个版本包含什么

- **虚拟屏启用回退（`rust/dx-display/src/vdd.rs`，+520 行）**：新增 `run_ps_body`（`CREATE_NO_WINDOW` 隐藏窗口的 `powershell.exe -NoProfile -NonInteractive -Command`，UTF-8 输出）与 `run_toggle_nodes` / `run_restart_nodes`：`pnputil` 失败且非 `UAC_CANCELLED(1223)` / `EXIT_NO_NODE(4)` 时日志「pnputil 没能切换设备状态，改用 PowerShell 再试一次。」并回退 `toggle_ps_body` / `restart_ps_body`（按实例 ID 调用 `Enable-PnpDevice` / `Disable-PnpDevice -Confirm:$false`，校验 `Status`）；开关超时 30 s、重启超时 40 s；重启为禁用 + 启用 + 校验 OK。
- **OEM 代码页解码（`rust/dx-display/src/win32.rs`，+68 行）**：`oem_code_page()` / `decode_oem()`；`run_capture` 收集 stdout+stderr 原始字节，`clean_pnputil_output` 去掉 PnP 标题行；含 GBK 字节单测。
- **完整错误链路（`display.rs` / `gui.rs`）**：`extend_inner` 拼入 `ensure.message`；`first_line()` 改为 `message_summary()`（合并全部非空行）；`APP_DATE="2026-12-21"`。
- **版本号**：3.2.2 / versionCode 82（`APP_DATE=2026-12-21`）；`STAGE` 仍为历史值 7；启动一次 UAC、无可见控制台窗口与两档日志保持不变（回退 PowerShell 在隐藏窗口运行）。
- **兼容性**：`settings.json` 旧键全部保留；协议、28 个 action、日志文件位置与轮转（2 MB → `.1`）不变；APK versionCode 82 可覆盖安装旧版 APK。

## 版本与产物

| 产物 | 大小 | SHA256 | 说明 |
|---|---|---|---|
| `DroidExtend-Setup-3.2.2.exe` | 28,338,063 | `0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697` | Windows 安装程序（推荐；Inno Setup；安装后为 `DroidExtend.exe`；安装本身仍会弹一次 UAC） |
| `DroidExtend.apk` | 157,987 B | `4f679f7bb6b2f418d043636079bb4e5f244eaebb8cc7f451da2735fa2de26d99` | 手机端 APK（versionCode 82 / versionName 3.2.2） |
| `dx-app-3.2.2.exe` | 5,573,632 B | `50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649` | 免安装单文件 Rust 宿主 |

6 个资产：`DroidExtend-Setup-3.2.2.exe`（Windows 安装程序，推荐；Inno Setup；安装后为 `DroidExtend.exe`；安装本身仍会弹一次 UAC）、`DroidExtend.apk`（手机端 APK，versionCode 82 / versionName 3.2.2）、`dx-app-3.2.2.exe`（免安装单文件 Rust 宿主）、`Stage16-AcceptanceReport-zh.md`（阶段 16 中文验收报告）、`Stage16-AcceptanceReport-en.md`（阶段 16 英文验收报告）、`Stage16-Evidence-and-Release.zip`（阶段 16 证据与发布材料归档）。

各资产大小与 SHA256 以正文末尾由 `cargo xtask release` 在发布时自动追加的校验表为准。

## 相对 3.2.1 的改动

- `rust/dx-display/src/vdd.rs`（+520 行）：`run_capture` 原始字节、`run_ps_body`、`run_toggle_nodes` / `run_restart_nodes`、`toggle_ps_body` / `restart_ps_body`、`clean_pnputil_output`、`ensure_on` 完整错误、7 个新单测（含 fake 脚本模拟回退与双失败）。
- `rust/dx-display/src/win32.rs`（+68 行）：`GetOEMCP` + `MultiByteToWideChar` → `oem_code_page()` / `decode_oem()`。
- `rust/dx-display/src/display.rs`：`extend_inner` 在 `ensure_on` 失败且状态非 Ready 时拼入 `ensure.message`。
- `rust/dx-app/src/cli/gui.rs`：`first_line()` → `message_summary()`；驱动安装/卸载/彻底关闭/禁用节点失败日志输出完整原因；`APP_DATE="2026-12-21"`。
- 版本字面量、资源与安装器：`rust/Cargo.toml`（3.2.2）、`rust/Cargo.lock`、`android/AndroidManifest.xml`（versionCode 82 / versionName 3.2.2）、`rust/dx-core/src/version.rs`、契约测试字面量、`rust/dx-app/assets/{changelog_zh.txt,changelog_en.txt}`（v3.2.2 条目，修复摘要在前）、`manual_zh/en.txt`（3.2.2 FAQ）、`tools/installer/DroidExtend.iss`（AppVer 3.2.2，其它安装器逻辑与 3.2.1 相同）。

## 验证记录

- 本版是正式版（非预发布）；发布后 GitHub Releases 的 latest 指向 `v3.2.2`。
- **门禁**（`run_gates.py`，2026-12-21 01:42–01:44）：fmt / clippy / `cargo test --offline --workspace` / `verify-version` / `DX_SYSTEM_LANG=en` 全绿，**39 suites / 1473 passed / 0 failed / 4 ignored**，`verify-version` `PASS (3.2.2, versionCode 82, 24 literals checked)`。
- **提权扩展屏真机探针**：**21/21 PASS**（2026-12-21 01:57:37–01:58:10，exe `50723fe4…`）：禁用态（problem 22）→ 自动启用节点（日志「虚拟屏已重新启用」）→ 拓展屏 `\\.\DISPLAY40 -> 1920x1080@60 at (-1920,0)` → 投屏开始 +6.5 s、首帧 +10.0 s、`采集 60 fps · 发送 10.0 Mbps · 手机 收 60 fps / 显示 60 fps · 16 ms`；134 样本 0 可见控制台窗口、0 新增 shell 子进程；干净退出。边界：同一次开机内 `pnputil /enable-device` 直接成功，本轮未触发回退（`fallback_used=False`）；跨重启 1167 场景已另行真机验证，回退与双失败由单测/集成测试覆盖。
- **全量镜像 e2e**（exe `50723fe4…` + APK vc82）：163/163（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22；minor1 首轮 18/22 因用户真实开机自启计划任务 \DroidExtend 干扰，经 admin_service 备份并临时移除任务后重跑 22/22 并恢复任务）。
- **安装器 3.2.1→3.2.2 静默升级真机检查**：通过 20/20（最终 Setup 28,338,063 B 0b337d7b… 经 admin_service 以 /SILENT /NORESTART 覆盖 D:\DroidExtend，3.2.1→3.2.2，Setup rc=0 2.70 s；注册表、快捷方式 gui、图标资源、APK 与无新目录均核对通过）。
- **verifier**：带条件 PASS（BLOCKER 0 / MAJOR 0 / MINOR 2 / OBS 8 / NIT 0；报告 docs/evidence/stage16/verifier-report.md）。

## 已知限制与未验证

- **稳定性未重跑**：按用户要求缩短测试时间，未重跑 40 分钟 GUI 稳定性测试；如实沿用阶段 13 的 1260 s / 2400 s（提前结束）记录，不做 PASS 声明。
- **回退仅覆盖 `pnputil` 失败**：`UAC_CANCELLED(1223)` 与 `EXIT_NO_NODE(4)` 不回退；`vdd_off_mode=deep` 退出后节点仍会被禁用，下次启动仍走回退。
- **已知边界**：PowerShell 回退仅在隐藏窗口按实例 ID 操作 VDD 节点，不改变启动一次 UAC 与无可见控制台窗口。
- **沿用既有边界**：更新包校验依赖 GitHub API 的 `sha256` 与发布正文的校验表，尚无代码签名与安装回执；IE 代理不支持 PAC；测速依赖手机 `toybox nc` 且投屏中结果偏低；USB 驱动因授权不随包；安装/卸载虚拟显示驱动仍以隐藏 PowerShell 运行 `vdd_install.ps1` / `vdd_uninstall.ps1`；CLI 子命令日志仍为 UTC + `[INFO]`；多指触摸、锁屏/来电中断未真机验证；`STAGE` 常量仍为 7；`--no-elevate` 模式下驱动开关不可用。

## 升级与回滚

- **从 3.2.1 升级**：退出正在运行的 DroidExtend（托盘图标 → 退出），运行 `DroidExtend-Setup-3.2.2.exe` 按提示下一步，或直接在程序内「检查更新」下载安装。安装向导会检测到旧版本并默认沿用上一次的安装位置（例如 `D:\DroidExtend`，显示目录复用提示）；设置、日志与用户数据默认保留；桌面快捷方式默认保持勾选并刷新。
- **从 3.0.2 及更早版本升级（必须手动一次）**：退出正在运行的 DroidExtend，运行 `DroidExtend-Setup-3.2.2.exe` 按提示下一步（安装本身弹一次 UAC）；设置、日志与用户数据默认保留。**3.0.2 及更早版本自身没有更新实现，不能通过程序内「检查更新」升级到 3.2.2；必须手动安装这一次。** 安装并启动 3.2.2 之后，后续版本可直接在程序内检查更新、下载并安装（2.4.9 也可手动运行安装包，或在程序内检查更新）。
- **回退**：退出 DroidExtend，运行 `DroidExtend-Setup-3.2.1.exe`（或 3.2.0/3.1.0/3.0.2/3.0.1/3.0.0/2.4.9）覆盖安装即可；旧安装包、分支与 tag 保留在 Releases 与 git 历史中。
- **驱动与手机端**：虚拟显示器驱动沿用既有安装，无需重装；手机端可继续使用旧 APK，或改用本版的 `DroidExtend.apk`（versionCode 82 / 3.2.2）。
- **数据**：`settings.json` 旧键全部保留；覆盖安装可回退。

---

# DroidExtend 3.2.2 — Stage 16: fix a virtual display that cannot be enabled after a reboot and error messages

This is the stable release after 3.2.1 (not a prerelease). 3.2.2 fixes a virtual display that cannot be enabled after a reboot and the error messages: (1) a virtual display node disabled across a reboot could not be enabled; (2) driver errors were mojibake and reduced to 「Microsoft PnP 工具」 (Microsoft PnP tool); (3) the error was reduced to 「设备节点存在，但屏幕未激活」 (the device node exists but the screen is not active). All other features, capture/encoding, touch, display topology, the protocol and the update chain are the same as 3.2.1; **the 3.2.1, 3.2.0, 3.1.0, 3.0.2, 3.0.1, 3.0.0 and 2.4.9 installers, branches and tags remain available for rollback.**

## What was fixed

- **A virtual display node disabled across a reboot can now be enabled automatically or manually**: the previous night's 「退出时彻底关闭虚拟屏」 (completely disable the virtual display on exit) (`vdd_off_mode=deep`) disables `ROOT\DISPLAY\0001` across a reboot; `pnputil /enable-device` then returned 1167 “device is not connected”, so automatic casting on boot / retry failed. Now when `pnputil` fails it automatically falls back to the hidden PowerShell `Enable-PnpDevice` (likewise for restart), and a double failure keeps both sides' details in the error.
- **Driver errors are no longer mojibake and no longer reduced to 「Microsoft PnP 工具」**: `pnputil` output is decoded with the system OEM code page (GBK/936) via `GetOEMCP` + `MultiByteToWideChar`, the 「Microsoft PnP 工具」 title line is removed, and the GUI log joins all non-empty lines to print the complete reason.
- **Errors give the complete reason**: when the extended display fails, the complete `ensure_on` error (「自动启用虚拟屏失败：…」 (failed to enable the virtual display automatically: …)) is appended to the error instead of only 「设备节点存在，但屏幕未激活」; driver install/uninstall/complete-shutdown/disable-node failure logs print the complete reason.

> **Important: 3.2.1 can check for updates and install 3.2.2 in-app; 3.0.2 and earlier have no update implementation (clicking 「检查更新」 (Check for updates) reports 「act checkUpdate 未实现」 (act checkUpdate not implemented)) and need one manual install of `DroidExtend-Setup-3.2.2.exe`.**

## What is in this release

- **Virtual-display enable fallback (`rust/dx-display/src/vdd.rs`, +520 lines)**: new `run_ps_body` (`powershell.exe -NoProfile -NonInteractive -Command` in a hidden `CREATE_NO_WINDOW` window, UTF-8 output) and `run_toggle_nodes` / `run_restart_nodes`: when `pnputil` fails and the failure is not `UAC_CANCELLED(1223)` / `EXIT_NO_NODE(4)`, it logs 「pnputil 没能切换设备状态，改用 PowerShell 再试一次。」 (pnputil could not change the device state; retrying with PowerShell) and falls back to `toggle_ps_body` / `restart_ps_body` (calls `Enable-PnpDevice` / `Disable-PnpDevice -Confirm:$false` by instance ID, verifies `Status`); toggle timeout 30 s, restart timeout 40 s; restart is disable + enable + verify OK.
- **OEM code page decoding (`rust/dx-display/src/win32.rs`, +68 lines)**: `oem_code_page()` / `decode_oem()`; `run_capture` collects the raw stdout+stderr bytes, `clean_pnputil_output` removes the PnP title line; includes a GBK byte unit test.
- **Complete error chain (`display.rs` / `gui.rs`)**: `extend_inner` appends `ensure.message`; `first_line()` becomes `message_summary()` (joins all non-empty lines); `APP_DATE="2026-12-21"`.
- **Version**: 3.2.2 / versionCode 82 (`APP_DATE=2026-12-21`); `STAGE` remains the historical value 7; one UAC at startup, no visible console window and the two log tiers are unchanged (the fallback PowerShell runs in a hidden window).
- **Compatibility**: all old `settings.json` keys are kept; the protocol, 28 actions, log file location and rotation (2 MB → `.1`) are unchanged; APK versionCode 82 can be installed over older APKs.

## Version and artifacts

| Artifact | Size | SHA256 | Description |
|---|---|---|---|
| `DroidExtend-Setup-3.2.2.exe` | 28,338,063 | `0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697` | Windows installer (recommended; Inno Setup; installs `DroidExtend.exe`; installation itself shows one UAC prompt) |
| `DroidExtend.apk` | 157,987 B | `4f679f7bb6b2f418d043636079bb4e5f244eaebb8cc7f451da2735fa2de26d99` | Android APK (versionCode 82 / versionName 3.2.2) |
| `dx-app-3.2.2.exe` | 5,573,632 B | `50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649` | Portable single-file Rust host |

6 assets: `DroidExtend-Setup-3.2.2.exe` (Windows installer, recommended; Inno Setup; installs `DroidExtend.exe`; installation itself shows one UAC prompt), `DroidExtend.apk` (Android APK, versionCode 82 / versionName 3.2.2), `dx-app-3.2.2.exe` (portable single-file Rust host), `Stage16-AcceptanceReport-zh.md` (Stage 16 Chinese acceptance report), `Stage16-AcceptanceReport-en.md` (Stage 16 English acceptance report), `Stage16-Evidence-and-Release.zip` (Stage 16 evidence and release archive).

Sizes and SHA256 of all assets are authoritative in the checksum table that `cargo xtask release` appends to the end of the body at publication.

## Changes since 3.2.1

- `rust/dx-display/src/vdd.rs` (+520 lines): `run_capture` raw bytes, `run_ps_body`, `run_toggle_nodes` / `run_restart_nodes`, `toggle_ps_body` / `restart_ps_body`, `clean_pnputil_output`, complete `ensure_on` error, 7 new unit tests (including fake scripts simulating the fallback and the double failure).
- `rust/dx-display/src/win32.rs` (+68 lines): `GetOEMCP` + `MultiByteToWideChar` → `oem_code_page()` / `decode_oem()`.
- `rust/dx-display/src/display.rs`: `extend_inner` appends `ensure.message` when `ensure_on` fails and the state is not Ready.
- `rust/dx-app/src/cli/gui.rs`: `first_line()` → `message_summary()`; driver install/uninstall/complete-shutdown/disable-node failure logs print the complete reason; `APP_DATE="2026-12-21"`.
- Version literals, resources and installer: `rust/Cargo.toml` (3.2.2), `rust/Cargo.lock`, `android/AndroidManifest.xml` (versionCode 82 / versionName 3.2.2), `rust/dx-core/src/version.rs`, contract-test literals, `rust/dx-app/assets/{changelog_zh.txt,changelog_en.txt}` (v3.2.2 entry, fix summary first), `manual_zh/en.txt` (3.2.2 FAQ), `tools/installer/DroidExtend.iss` (AppVer 3.2.2; all other installer logic is the same as 3.2.1).

## Verification record

- This is a stable release (not a prerelease); after publication GitHub Releases `latest` points to `v3.2.2`.
- **Gates** (`run_gates.py`, 2026-12-21 01:42–01:44): fmt / clippy / `cargo test --offline --workspace` / `verify-version` / `DX_SYSTEM_LANG=en` all green, **39 suites / 1473 passed / 0 failed / 4 ignored**, `verify-version` `PASS (3.2.2, versionCode 82, 24 literals checked)`.
- **Elevated extended-display real-device probe**: **21/21 PASS** (2026-12-21 01:57:37–01:58:10, exe `50723fe4…`): disabled state (problem 22) → automatic node enable (log 「虚拟屏已重新启用」 (virtual display re-enabled)) → extended display `\\.\DISPLAY40 -> 1920x1080@60 at (-1920,0)` → casting started +6.5 s, first frame +10.0 s, `采集 60 fps · 发送 10.0 Mbps · 手机 收 60 fps / 显示 60 fps · 16 ms`; 134 samples with 0 visible console windows and 0 new shell child processes; clean exit. Boundary: within the same boot `pnputil /enable-device` succeeds directly, so this round did not trigger the fallback (`fallback_used=False`); the cross-reboot 1167 case was separately verified on the real device, and the fallback and double failure are covered by unit/integration tests.
- **Full mirror e2e** (exe `50723fe4…` + APK vc82): 163/163 (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; the first minor1 run scored 18/22 because of the user's real autostart scheduled task \DroidExtend, which was backed up and temporarily removed via admin_service before rerunning to 22/22 and restoring the task).
- **Installer 3.2.1→3.2.2 silent upgrade real-device check**: passed 20/20 (final Setup 28,338,063 B 0b337d7b… installed via admin_service with /SILENT /NORESTART over D:\DroidExtend, 3.2.1→3.2.2, Setup rc=0 in 2.70 s; registry, shortcut argument gui, icon resource, APK and no new directory all verified).
- **Verifier**: conditional PASS (BLOCKER 0 / MAJOR 0 / MINOR 2 / OBS 8 / NIT 0; report docs/evidence/stage16/verifier-report.md).

## Known limitations and unverified items

- **Stability not re-run**: the 40-minute GUI stability run was not repeated at the user's request (shorter testing); Stage 13's 1260 s / 2400 s (early-ended) record stands honestly, with no PASS claim.
- **The fallback only covers `pnputil` failures**: `UAC_CANCELLED(1223)` and `EXIT_NO_NODE(4)` do not fall back; after `vdd_off_mode=deep` exit the node is still disabled and the next start still uses the fallback.
- **Known boundary**: the fallback PowerShell only operates on the VDD node by instance ID in a hidden window and does not change the one UAC at startup or the absence of a visible console window.
- **Existing boundaries**: update package verification relies on the GitHub API `sha256` and the release body's checksum table, with no code signing or install receipt yet; IE proxy does not support PAC; the speed test relies on the phone's `toybox nc` and reads low while casting; the USB driver is not bundled for licensing reasons; installing/uninstalling the virtual display driver still runs `vdd_install.ps1` / `vdd_uninstall.ps1` in a hidden PowerShell; CLI subcommand logs remain UTC + `[INFO]`; multi-finger touch and lock-screen/incoming-call interruption are not verified on the real device; the `STAGE` constant is still 7; driver toggling is unavailable under `--no-elevate`.

## Upgrade and rollback

- **From 3.2.1**: quit the running DroidExtend (tray icon → Exit), run `DroidExtend-Setup-3.2.2.exe` and follow the wizard, or use 「检查更新」 (Check for updates) in-app. The wizard detects the older version and reuses the previous install folder by default (for example `D:\DroidExtend`, with the directory-reuse note); settings, logs and user data are kept by default; the desktop shortcut stays checked by default and is refreshed.
- **From 3.0.2 and earlier (one manual install required)**: quit the running DroidExtend, run `DroidExtend-Setup-3.2.2.exe` and follow the wizard (installation shows one UAC prompt); settings, logs and user data are kept by default. **3.0.2 and earlier have no update implementation of their own and cannot update to 3.2.2 through in-app 「检查更新」; this one manual install is required.** After 3.2.2 is installed and started, later versions can be checked, downloaded and installed in-app directly (2.4.9 can also run the installer manually or check for updates in-app).
- **Rollback**: quit DroidExtend and run `DroidExtend-Setup-3.2.1.exe` (or 3.2.0/3.1.0/3.0.2/3.0.1/3.0.0/2.4.9) to overwrite-install; the old installers, branches and tags are kept in Releases and git history.
- **Driver and phone**: the virtual display driver keeps its existing installation and needs no reinstall; the phone can keep using the old APK or switch to this release's `DroidExtend.apk` (versionCode 82 / 3.2.2).
- **Data**: all old `settings.json` keys are kept; an overwrite install rolls back.
