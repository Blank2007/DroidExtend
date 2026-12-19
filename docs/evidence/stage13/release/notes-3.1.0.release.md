# DroidExtend 3.1.0 — 阶段 13：启动一次 UAC 自提权、去 PowerShell/cmd 窗口与日志两档

这是 3.0.2 之后的正式版（非预发布）。它集中解决用户提出的三件事：**① 开启软件时只请求一次管理员权限（UAC），之后整个会话不再弹**；**② 后台不再出现 PowerShell / cmd 窗口**；**③ 日志删掉鼠标绘制数据与调试残留，默认恢复 2.x 的简洁输出，用户可在设置里自行勾选「完整日志」**。采集/编码、触摸、显示拓扑与协议均未改动；**3.0.2、3.0.1、3.0.0 与 2.4.9 的安装包、分支与 tag 仍保留，可随时回退。**

## 这个版本包含什么

- **一次 UAC 自提权**：GUI（以及 `--fix-display`）启动时若当前不是管理员，会通过 `ShellExecuteExW runas` 重新拉起自己并只请求一次 UAC；此后整个会话内驱动的启用/禁用/重启都在同一管理员进程内直接完成，不再弹 UAC。用户取消或提权失败会弹原生 `MessageBoxW` 说明并以退出码 1 结束；`--no-elevate` / `DX_NO_ELEVATE` 仅用于测试或降级（该模式下驱动开关不可用）。
- **去 PowerShell / cmd 窗口**：虚拟显示设备节点操作从 PowerShell 脚本改为直接调用系统 `pnputil.exe`（`/enable-device` `/disable-device` `/restart-device`，隐藏运行、20 s 超时）；`reg` / `schtasks` 自启读写、采集器（DroidCapture/ffmpeg）、adb、驱动安装/卸载脚本等所有子进程一律 `CREATE_NO_WINDOW`；托盘通知改为原生 `Shell_NotifyIconW` 气泡；打开链接/目录改用 `ShellExecuteW`。
- **日志两档**：默认简洁模式与 2.x 一致——本地时间、无 `[INFO]`/`[DEBUG]` 级别标签、不输出 `  [native]` 启动诊断与 `pointer shape` 鼠标绘制细节，只保留 `原生采集输出:`、`手机: decoder …`、`编码器 … / 采集 …`、统计行与起停/收尾行；`设置 → 启动与退出 → 日志` 新增复选框「完整日志（包含诊断和鼠标绘制细节）」（`logVerbose` / `log_verbose`，默认关闭），勾选后立即生效并持久化到 `settings.json`，输出全部 `[INFO]`/`[DEBUG]` 诊断与鼠标绘制行。
- **版本号**：3.1.0 / versionCode 79（`cargo xtask bump minor` 同步 8 个文件 24 处版本字面量；`verify-version` PASS：3.1.0，versionCode 79，24 literals checked）。
- **产物**：`dx-app-3.1.0.exe` 4,901,888 B / SHA256 `a3d1daaf39d98876c9d52a5a7ded5f784cc743b659742c94f4531640c316835a`（`--version` 输出 `DroidExtend 3.1.0 (stage 7: gui-app-integration)`）；`DroidExtend.apk` 157,987 B / SHA256 `628d1270…`（versionCode 79 / versionName 3.1.0；Android 侧仅版本号变化）；`DroidExtend-Setup-3.1.0.exe` 28,168,109 B / SHA256 `4657defd17741122a18f9f7a17886013ac1088ac8a464f04a47298b508809b22`（发布前冻结，内嵌最终 README 快照）。
- **兼容性**：`settings.json` 旧键全部保留（新增 `log_verbose`，默认 `false`）；协议、28 个 action、日志文件位置与轮转（2 MB → `.1`）不变；APK versionCode 79 可覆盖安装旧版 APK。

## 相对 3.0.2 的改动

- 新增 `rust/dx-app/src/win.rs`（提权 / 原生弹窗 / Shell 打开 / 控制台附件）；`main.rs` release 使用 `windows_subsystem = "windows"`；`cli.rs` 与 `cli/gui.rs` 接入启动自提权、单实例激活、`hidden_command`、日志两档与设置桥接。
- `dx-display/src/vdd.rs` 改原生 `pnputil` 并清理旧 UAC 文案；`dx-display/src/win32.rs` 精简；`dx-session/src/watchdog.rs` 移除旧 UAC 提示。
- `dx-core/src/{clock.rs,log.rs,settings.rs}`：本地时间格式化、运行时日志级别/级别前缀切换、`log_verbose` 设置；`dx-shell/src/{tray.rs,single.rs,gui.rs,bridge.rs,web/app.js}`：原生气泡、单实例检测、内部日志降 debug、`logVerbose` 表单字段。
- `rust/dx-app/assets/{about,changelog,manual}_{zh,en}.txt` 与 README 中英同步到 3.1.0；`tools/installer/DroidExtend.iss` 仅版本号变化。
- `rust/xtask/src/release.rs`：`set_version_updates_every_literal_and_passes_check` 改为只统计工作区包块，避免与 `Cargo.lock` 中 `webkit2gtk 3.1.0` 版本号碰撞（发布前门禁修复，仅测试代码，不影响产物字节）。
- 35 个文件修改 + 1 个新增文件（`35 files changed, 1771 insertions(+), 978 deletions(-)` 不含新增文件行）。

## 资产

- `DroidExtend-Setup-3.1.0.exe` — Windows 安装程序（推荐；Inno Setup；安装后为 `DroidExtend.exe`；安装本身仍会弹一次 UAC）。
- `DroidExtend.apk` — 手机端 APK（versionCode 79 / versionName 3.1.0）。
- `dx-app-3.1.0.exe` — 免安装单文件 Rust 宿主。
- `Stage13-AcceptanceReport-zh.md` — 阶段 13 中文验收报告。
- `Stage13-AcceptanceReport-en.md` — 阶段 13 英文验收报告。
- `Stage13-Evidence-and-Release.zip` — 阶段 13 证据与发布材料归档。

各资产大小与 SHA256 见正文末尾的「校验」表（由 `cargo xtask release` 在发布时自动生成）。

## 验证与发布记录

- 本版是正式版（非预发布）；发布后 GitHub Releases 的 latest 指向 `v3.1.0`。
- **门禁**（`D:\probe_test\stage13\gates\`，`docs/evidence/stage13/gates/`；2026-12-20 02:51–02:53）：`cargo fmt --all -- --check` 退出 0；`cargo clippy --offline --workspace --all-targets -- -D warnings` 退出 0；`cargo test --offline --workspace` **39 suites / 1388 passed / 0 failed / 0 ignored**；`cargo xtask check` 退出 0（39 suites / 1388 passed）；`cargo xtask verify-version` 退出 0（3.1.0，versionCode 79，24 literals checked）；`DX_SYSTEM_LANG=en cargo test --offline --workspace` 39 suites / 1388 passed / 0 failed。
- **真机日志探针**（最终 exe `a3d1daaf…`）：`probe_verbose2.py`（mirror/gdigrab）**28/28**；`probe_native_verbose.py`（native/NVENC + 窗口/子进程审计）**34/34**，869 次窗口审计采样零可见控制台/shell 窗口。
- **真机全量 e2e**（最终 exe `a3d1daaf…`，mirror 模式 `--no-elevate`）：首轮 162/163（仅 mirror120 采集瞬时 94 fps），单独重跑 mirror120 24/24，合计 **163/163**（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22）。
- **扩展屏 UAC 自提权真机测试**（用户于 02:16:59–02:17:22 在 consent.exe 点击「是」）：探针 **21/22**（唯一失败为非提权探针 `WM_CLOSE` 被 UIPI 拦截），用户手动关窗收尾 **5/5**；`consent.exe` 全程仅 1 次、流开始后 0 次、关窗 0 次；扩展屏 `\\.\DISPLAY31` 1920x1080@60 显示、手机首帧上屏、host 统计 `采集 60 fps · 发送 9.4 Mbps · 手机 收 60 fps / 显示 60 fps · 17 ms`、logcat `perf fps=60 mbps=9.50 latency_p50_ms=17 latency_p90_ms=22 latency_max_ms=41`、`no_console_windows=[]`、`no_shell_children=[]`；关窗后驱动已关闭、无残留。
- **GUI 稳定性**：`gui_stability13.py` 于 02:23:43 启动，按用户「立即发布、停下所有任务」要求于 02:44:45 提前结束（1260 s / 2400 s，43 采样，`alive=true`、`window_alive=true`，4 次交互全部正常，RSS 27.15 MB，CPU 0.94%）；**未跑满 40 分钟**，如实记录。
- **独立 verifier**：`docs/evidence/stage13/verifier-report.md` 结论 **带条件 PASS**（BLOCKER 0）；三项需求均 PASS；MAJOR-1（`xtask` 版本号碰撞测试）已在发布前修复；MINOR-1（CLI 子命令日志仍 UTC + `[INFO]`）接受并记录为 3.1.1 候选；MINOR-2（误判最终 exe 缺全量 e2e）已由 lead 核对澄清；40 分钟稳定性与最终 Setup 哈希在 verifier 收束时尚未完成，分别由本报告 §4.6 与上文冻结哈希补足。
- 验证复核、范围与边界见随附 `Stage13-AcceptanceReport-zh.md` / `Stage13-AcceptanceReport-en.md` 与 `Stage13-Evidence-and-Release.zip`。
- 回退保障：3.0.2、3.0.1、3.0.0 与 2.4.9 的安装包、分支与 tag 均未删除，可随时重装回退。

## 已知限制与未验证

- **CLI 子命令日志**：`display status --json` 等 CLI 子命令打开日志时仍写 UTC 时间与 `[INFO]` 级别；与 GUI 共用 `DroidExtend.log` 时简洁模式下可能出现少量带级别/UTC 的 CLI 行（GUI 正常使用不受影响，MINOR-1，留待 3.1.1）。
- **40 分钟稳定性未跑满**：本次提前至 21 分钟结束（43 采样、4 次交互全部正常、存活、内存稳定在 27 MB）；未覆盖 2400 s 全程与最终退出段。
- **安装器未重演**：3.1.0 安装器相对 3.0.2 仅改 AppVer 与内嵌 README，本阶段未执行真实安装 / 覆盖升级 / 卸载；冻结构建于 02:57，内嵌的是发布前（02:56）的 README 快照，发布后回填的发布事实不在该快照内。
- **取消/失败 UAC 分支**：主路径由用户实际点「是」验证；取消/失败由代码审查与 `MessageBoxW` 退出码 1 逻辑确认，未获得正式自动化通过证据。
- **隐藏的 PowerShell**：安装 / 卸载虚拟显示驱动仍在管理员进程内以 `CREATE_NO_WINDOW` 隐藏运行 `vdd_install.ps1` / `vdd_uninstall.ps1`；PowerShell 损坏时管理员可手动运行 `tools\vdd_install_cmd.bat`。
- **沿用既有边界**：`checkUpdate` / `installUpdate` 等 5 个界面入口仍返回 `E_UNIMPLEMENTED`；多指触摸、锁屏/来电中断未真机验证；Win32 `SendInput` 拒绝/吞掉分支仅源码与单测；`STAGE` 常量仍为 7；本地时间换算使用当前时区规则（历史时刻跨 DST 边界可能偏差 1 小时）；`--no-elevate` 模式下驱动开关不可用。
- **阶段 14+ 暂停**：按用户要求发布 3.1.0 后停止后续阶段与后台任务，等待用户指示。

## 升级与回滚

- **从 3.0.2 / 3.0.1 / 3.0.0 升级**：退出正在运行的 DroidExtend（托盘图标 → 退出），运行 `DroidExtend-Setup-3.1.0.exe` 按提示下一步即可（安装本身弹一次 UAC）；设置、日志与用户数据默认保留。升级后启动程序会再请求一次管理员权限（每次启动一次）。
- **从 2.4.9 升级**：可在 2.4.9 程序内检查更新（3.0.2 起已修复 `/DIR=D:` 报错）或手动运行 `DroidExtend-Setup-3.1.0.exe`。
- **回退**：退出 DroidExtend，运行 `DroidExtend-Setup-3.0.2.exe`（或 3.0.1/3.0.0/2.4.9）覆盖安装即可；旧安装包、分支与 tag 保留在 Releases 与 git 历史中。
- **驱动与手机端**：虚拟显示器驱动沿用既有安装，无需重装；手机端可继续使用旧 APK，或改用本版的 `DroidExtend.apk`（versionCode 79 / 3.1.0）。

---

# DroidExtend 3.1.0 — Stage 13: one UAC elevation at startup, no PowerShell/cmd windows, two log modes

This is the stable release after 3.0.2 (not a prerelease). It focuses on three things the user asked for: **(1) the program asks for administrator rights (UAC) only once at startup and never again for the rest of the session; (2) no PowerShell / cmd console window appears in the background; (3) the log drops mouse-shape data and debug leftovers, returns to the compact 2.x output by default, and offers a "完整日志" (verbose log) option in Settings.** Capture/encoding, touch, display topology and the protocol are unchanged; **the 3.0.2, 3.0.1, 3.0.0 and 2.4.9 installers, branches and tags remain available for rollback.**

## What is in this release

- **One UAC elevation at startup**: when the GUI (or `--fix-display`) starts without administrator rights it relaunches itself via `ShellExecuteExW runas` and shows exactly one UAC prompt; after that, driver enable/disable/restart all run inside the same elevated process with no further UAC prompts. Cancelling or failing shows a native `MessageBoxW` and exits with code 1; `--no-elevate` / `DX_NO_ELEVATE` exists only for tests/fallback (driver toggles are unavailable in that mode).
- **No PowerShell / cmd windows**: virtual-display device-node operations call the system `pnputil.exe` directly (`/enable-device` `/disable-device` `/restart-device`, hidden, 20 s timeout) instead of a PowerShell script; `reg` / `schtasks` autostart reads and writes, capturers (DroidCapture/ffmpeg), adb, and the driver install/uninstall scripts all run with `CREATE_NO_WINDOW`; tray notifications use a native `Shell_NotifyIconW` balloon; opening links/directories uses `ShellExecuteW`.
- **Two log modes**: the default compact mode matches 2.x — local time, no `[INFO]`/`[DEBUG]` level tags, no `  [native]` startup diagnostics and no `pointer shape` mouse-shape lines, keeping only `原生采集输出:`, `手机: decoder …`, `编码器 … / 采集 …`, the stats line and start/stop/teardown lines. Settings → Startup and exit → Log adds a checkbox 「完整日志（包含诊断和鼠标绘制细节）」 (`logVerbose` / `log_verbose`, default off); enabling it takes effect immediately and persists to `settings.json`, emitting all `[INFO]`/`[DEBUG]` diagnostics and mouse-shape lines.
- **Version**: 3.1.0 / versionCode 79 (`cargo xtask bump minor` updated 8 files and 24 version literals; `verify-version` PASS: 3.1.0, versionCode 79, 24 literals checked).
- **Artifacts**: `dx-app-3.1.0.exe` 4,901,888 B / SHA256 `a3d1daaf39d98876c9d52a5a7ded5f784cc743b659742c94f4531640c316835a` (`--version` prints `DroidExtend 3.1.0 (stage 7: gui-app-integration)`); `DroidExtend.apk` 157,987 B / SHA256 `628d1270…` (versionCode 79 / versionName 3.1.0; Android side version bump only); `DroidExtend-Setup-3.1.0.exe` 28,168,109 B / SHA256 `4657defd17741122a18f9f7a17886013ac1088ac8a464f04a47298b508809b22` (frozen before release, embeds the final pre-release README snapshot).
- **Compatibility**: all existing `settings.json` keys are kept (new `log_verbose`, default `false`); protocol, 28 actions, log file location and rotation (2 MB → `.1`) are unchanged; APK versionCode 79 can overwrite-install older APKs.

## Changes since 3.0.2

- New `rust/dx-app/src/win.rs` (elevation / native message box / Shell open / console attach); `main.rs` release uses `windows_subsystem = "windows"`; `cli.rs` and `cli/gui.rs` wire startup self-elevation, single-instance activation, `hidden_command`, the two log modes and the settings bridge.
- `dx-display/src/vdd.rs` now calls native `pnputil` and drops the old UAC wording; `dx-display/src/win32.rs` is trimmed; `dx-session/src/watchdog.rs` loses the legacy UAC hint.
- `dx-core/src/{clock.rs,log.rs,settings.rs}`: local-time formatting, runtime log-level/level-prefix switching and the `log_verbose` setting; `dx-shell/src/{tray.rs,single.rs,gui.rs,bridge.rs,web/app.js}`: native balloon, single-instance check, internal logs demoted to debug, `logVerbose` form field.
- `rust/dx-app/assets/{about,changelog,manual}_{zh,en}.txt` and both READMEs updated to 3.1.0; `tools/installer/DroidExtend.iss` only changes the version.
- `rust/xtask/src/release.rs`: `set_version_updates_every_literal_and_passes_check` now counts only workspace package blocks, avoiding the version collision with `webkit2gtk 3.1.0` in `Cargo.lock` (pre-release gate fix, test code only, does not change artifact bytes).
- 35 modified files + 1 new file (`35 files changed, 1771 insertions(+), 978 deletions(-)`, excluding the new file).

## Assets

- `DroidExtend-Setup-3.1.0.exe` — Windows installer (recommended; Inno Setup; installs `DroidExtend.exe`; installation itself still shows one UAC prompt).
- `DroidExtend.apk` — phone APK (versionCode 79 / versionName 3.1.0).
- `dx-app-3.1.0.exe` — portable single-file Rust host.
- `Stage13-AcceptanceReport-zh.md` — Stage 13 acceptance report (Chinese).
- `Stage13-AcceptanceReport-en.md` — Stage 13 acceptance report (English).
- `Stage13-Evidence-and-Release.zip` — Stage 13 evidence and release archive.

Sizes and SHA256 of every asset are in the 「校验」 table at the end of the release body (generated automatically by `cargo xtask release`).

## Verification and release record

- This is a stable release (not a prerelease); after publication GitHub Releases `latest` points to `v3.1.0`.
- **Gates** (`D:\probe_test\stage13\gates\`, `docs/evidence/stage13/gates/`; 2026-12-20 02:51–02:53): `cargo fmt --all -- --check` exit 0; `cargo clippy --offline --workspace --all-targets -- -D warnings` exit 0; `cargo test --offline --workspace` **39 suites / 1388 passed / 0 failed / 0 ignored**; `cargo xtask check` exit 0 (39 suites / 1388 passed); `cargo xtask verify-version` exit 0 (3.1.0, versionCode 79, 24 literals checked); `DX_SYSTEM_LANG=en cargo test --offline --workspace` 39 suites / 1388 passed / 0 failed.
- **Real-device log probes** (final exe `a3d1daaf…`): `probe_verbose2.py` (mirror/gdigrab) **28/28**; `probe_native_verbose.py` (native/NVENC + window/child-process audit) **34/34**, with zero visible console/shell windows across 869 audit samples.
- **Full real-device e2e** (final exe `a3d1daaf…`, mirror mode `--no-elevate`): first round 162/163 (only mirror120 capture dipped to 94 fps), mirror120 rerun 24/24, **163/163** combined (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22).
- **Extend-mode UAC self-elevation on the real device** (user clicked "Yes" on consent.exe at 02:16:59–02:17:22): probe **21/22** (the only failure was the non-elevated probe's `WM_CLOSE` blocked by UIPI), manual window-close teardown **5/5**; exactly one `consent.exe` prompt in total, zero after streaming started and zero on close; extend display `\\.\DISPLAY31` 1920x1080@60 shown, first frame rendered on the phone, host stats `采集 60 fps · 发送 9.4 Mbps · 手机 收 60 fps / 显示 60 fps · 17 ms`, logcat `perf fps=60 mbps=9.50 latency_p50_ms=17 latency_p90_ms=22 latency_max_ms=41 dropped_out=1 skipped=10 net_ms=1 dec_ms=15 iq_ms=2 codec_ms=11 samples=121`, `no_console_windows=[]`, `no_shell_children=[]`; after close the driver is off with no leftovers.
- **GUI stability**: `gui_stability13.py` started 02:23:43 and was stopped early at 02:44:45 at the user's request ("publish now and stop all tasks"): 1260 s / 2400 s, 43 samples, `alive=true`, `window_alive=true`, all 4 interactions OK, RSS 27.15 MB, CPU 0.94%; **the full 40 minutes were not completed**, recorded as-is.
- **Independent verifier**: `docs/evidence/stage13/verifier-report.md` concluded **conditional PASS** (BLOCKER 0); all three requirements PASS; MAJOR-1 (the `xtask` version-collision test) was fixed before release; MINOR-1 (CLI subcommands still log UTC + `[INFO]`) was accepted and recorded as a 3.1.1 candidate; MINOR-2 (incorrectly claiming the final exe lacked the full e2e) was clarified by the lead; the 40-minute stability run and final Setup hash were still pending when the verifier wrapped up and are supplied by §4.6 and the frozen hashes above.
- See the attached `Stage13-AcceptanceReport-zh.md` / `Stage13-AcceptanceReport-en.md` and `Stage13-Evidence-and-Release.zip` for review scope and boundaries.
- Rollback: the 3.0.2, 3.0.1, 3.0.0 and 2.4.9 installers, branches and tags are kept; reinstall any of them to roll back.

## Known limitations and unverified items

- **CLI subcommand logs**: CLI subcommands such as `display status --json` still write UTC timestamps and `[INFO]` levels when they open the log; when sharing `DroidExtend.log` with the GUI, a few CLI lines with level/UTC may appear in compact mode (normal GUI use is unaffected; MINOR-1, left for 3.1.1).
- **40-minute stability not completed**: stopped early at 21 minutes (43 samples, 4 interactions OK, alive, memory stable around 27 MB); the full 2400 s and the final exit phase were not covered.
- **Installer not re-exercised**: relative to 3.0.2 the 3.1.0 installer only changes AppVer and the embedded README; no real install / overwrite upgrade / uninstall was run in this stage. The frozen build was made at 02:57 and embeds the pre-release README snapshot (02:56); post-release facts backfilled into docs are not in that snapshot.
- **UAC cancel/failure branch**: the main path was verified with the user actually clicking "Yes"; cancel/failure is confirmed by code review and the `MessageBoxW` + exit-code-1 logic, without formal automated pass evidence.
- **Hidden PowerShell**: installing/uninstalling the virtual display driver still runs `vdd_install.ps1` / `vdd_uninstall.ps1` hidden with `CREATE_NO_WINDOW` inside the elevated process; if PowerShell is broken, an administrator can run `tools\vdd_install_cmd.bat` manually.
- **Existing boundaries**: five UI entry points (`checkUpdate` / `installUpdate` etc.) still return `E_UNIMPLEMENTED`; multi-finger touch and lock screen / incoming-call interruption are not verified on a real device; the Win32 `SendInput` rejected/swallowed branches are covered only by source review and unit tests; `STAGE` remains 7; local-time conversion uses current time-zone rules (historical timestamps across a DST boundary may be off by 1 hour); driver toggles are unavailable under `--no-elevate`.
- **Stage 14+ paused**: per the user's request, later stages and background tasks stop after 3.1.0 is published, awaiting instructions.

## Upgrading and rolling back

- **From 3.0.2 / 3.0.1 / 3.0.0**: quit DroidExtend (tray icon → Quit), run `DroidExtend-Setup-3.1.0.exe` and click through (installation shows one UAC prompt); settings, logs and user data are kept by default. Each launch of the program will then request administrator rights once.
- **From 2.4.9**: use the in-app update check in 2.4.9 (the `/DIR=D:\` error is fixed since 3.0.2) or run `DroidExtend-Setup-3.1.0.exe` manually.
- **Rollback**: quit DroidExtend and run `DroidExtend-Setup-3.0.2.exe` (or 3.0.1/3.0.0/2.4.9) to overwrite-install; old installers, branches and tags stay in Releases and git history.
- **Driver and phone**: the virtual display driver is reused and needs no reinstall; the phone can keep the old APK or switch to this release's `DroidExtend.apk` (versionCode 79 / 3.1.0).
