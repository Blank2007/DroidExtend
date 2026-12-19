# DroidExtend 阶段 13（v3.1.0）独立验证报告

- 日期：2026-12-20 02:48（Asia/Shanghai，UTC+8）
- 仓库：`D:\dsh projects\droid-extend`，分支 `rust-rewrite`，HEAD `a6d8b9d`（工作区 35 文件修改 + 新文件 `rust/dx-app/src/win.rs`，未提交）
- 执行者：verifier（由 lead 指派的独立验证 agent）。报告截止时本验证仍在收束中（用户要求立即停止所有任务、尽快发布 3.1.0，验证据此提前收尾，未再运行任何测试）。
- 权限与约束：只读审查，未修改仓库源码/README/docs 报告以外文件，未构建/发版/推送，未操作真机，未运行会弹 UAC 的命令，未干扰 `D:\probe_test\stage13\stability40` 与 DroidExtend 进程。
- 本报告同时保存于：`docs/evidence/stage13/verifier-report.md` 与 `D:\probe_test\stage13\verifier-report.md`。

## 1. 范围与执行者声明

审查范围：
1. 用户三条验收需求对应的实现代码（未提交 diff，33 个修改文件 + `win.rs`）：UAC 提权与单实例、所有子进程/窗口路径、日志模块与设置、托盘/通知、about/manual/changelog/README、版本号。
2. 既有验证材料：`D:\probe_test\stage13\` 下的 `uac-extend\result.json`、`probe.log`、`host-run.log`、`close-result.json`、`probe_verbose2.py` + `probe_verbose2_run6.log`、`probe_native_verbose.py` + `probe_native_verbose_run2.log` + `native-verbose\native_verbose.json`、`real-full-3.1.0-final.log`、exe/Setup 哈希、`stability40\` 状态文件、`gates\` 门禁日志。
3. 独立离线检查：`cargo clippy --offline --workspace --all-targets`（verifier 自己运行，仅编译检查，无警告、正常 Finished）；`cargo test --offline` 单元测试由 lead 在门禁中运行，verifier 核对了日志；verifier 阅读了测试隔离方式（dx-app 集成测试均 headless + TempDir 隔离，不动真实用户数据/注册表）。

声明：本报告中的“已核实”指 verifier 直接读取了对应源码/日志/JSON 原文；凡仅由 lead/Hermes 声明而未能独立核对的内容，均在“未验证项/边界”中列出。

## 2. 结论

**总体：带条件 PASS（功能验收 PASS；门禁未全绿——存在 1 项 MAJOR 测试失败，需发布前处理或明确豁免）。**

- 三条用户需求均有实现代码与真机/探针证据支撑：
  - UAC 仅在启动时请求一次：真机探针 `consent.exe` 全程仅 1 次（流开始后 0 次、关窗收尾 0 次）。
  - 无可见 PowerShell/cmd/控制台窗口：uac-extend 与 native_verbose 两轮进程/窗口审计均未发现可见控制台、`powershell.exe`、`cmd.exe` 或黑框窗口；唯一 PowerShell 用于 VDD 安装/卸载脚本且以 `CREATE_NO_WINDOW` 隐藏执行。
  - 日志简洁模式/完整日志切换、本地时间、去级别标签、设置持久化、原生气泡、about/manual/changelog 更新均已核实；verbose2 28/28、native_verbose 34/34 覆盖简洁/完整/重启持久化与 native+gdigrab 两种采集。
- 不能宣称全绿的原因：
  - **MAJOR-1（门禁）**：`cargo test --offline --workspace` 失败（exit 101），唯一失败为 `xtask` 的 `release::tests::set_version_updates_every_literal_and_passes_check`（断言 left: 2, right: 0）。根因是 `rust/Cargo.lock` 中第三方 crate `webkit2gtk` / `webkit2gtk-sys` 的版本恰好为 `3.1.0`（`rust/Cargo.lock:2247`、`:2271`），`set_version` 将工作区从 3.1.0 升到 3.1.1 后仍残留 2 处 `version = "3.1.0"`，测试断言残留为 0。这是测试夹具/版本号碰撞问题，不影响产品运行时代码与三条需求，但使“全量测试通过”门禁不成立。
  - 40 分钟 GUI 稳定性测试因用户要求提前终止：实际运行 1260s/2400s（约 21 分钟，43 次采样），停止时 alive=true、window_alive=true、RSS 27.15 MB、CPU 0.94%，已完成 4 次交互（含 900s 最小化恢复、1200s about/settings 开关，截图非空白）；无 `stability.json`/`STABILITY.md` 终稿。
  - 最终 exe `a3d1daaf…` 未重跑全量 e2e：`real-full-3.1.0-final.log` 的 163/163 是更早的 exe `dbd93291`（早于 `bridge.rs` 的 logVerbose 修复 01:02:57 与 `vdd.rs` 修改 01:20:39）。最终 exe 由 verbose2（28/28）、native_verbose（34/34）、uac-extend（21/22 + 手动关窗 5/5）覆盖。
- 无 BLOCKER。MINOR 2 项（见 §4）。

## 3. 逐需求核查表

| 需求 | 核查项（代码/证据） | 结果 | 边界/备注 |
| --- | --- | --- | --- |
| 1. 启动时请求一次 UAC，后续不再要求 | `win.rs`：`ensure_elevated`→`AlreadyAdmin/Relaunched/Skipped/Cancelled/Failed`，`ShellExecuteExW runas`+`--no-elevate`/`DX_NO_ELEVATE` 跳过，`quote_arg` 按 MSVC 规则转义；`gui.rs:3383-3436` `gui_launch_gate` 先单例（`single::instance_running`）再提权，取消/失败弹 `MessageBoxW` 并退出码 1；`cli.rs` `elevate_early` 覆盖 GUI 入口与 `--fix-display`（非 `--json/--no-box`）；`vdd.rs` 驱动启停/安装均要求已提权（非管理员返回 `EXIT_ADMIN_REQUIRED=2` 与中文提示）；release 构建才提权（debug 不弹）；`main.rs` release `windows_subsystem=windows` + attach console。证据：`uac-extend/result.json` `consent_episodes=1`（pids [23632]）、`after_stream=0`、`no_uac_during_shutdown=0`、elevated pid 6412（ppid 原启动器 27764，launcher exit=0）、`single_uac_prompt_or_none_auto` PASS；`close-result.json` `no_uac_on_close` 5/5 PASS。 | PASS | 安装器仍 `PrivilegesRequired=admin`（安装本身弹 1 次 UAC，属既有设计）；非提权/取消/失败路径以代码审查+离线单测确认，未做真机全流程（避免弹 UAC）。 |
| 2. 不出现可见 PowerShell/cmd/黑框窗口 | `vdd.rs`：原生 `pnputil.exe`（`CREATE_NO_WINDOW`）+ `run_direct` 隐藏执行 PS 脚本（`run_ps_file`，读日志后清理），`set_enabled_fast` 不再回退 PowerShell；`gui.rs:268-273` `hidden_command`（`CREATE_NO_WINDOW`）用于 `reg`/`schtasks`（语言/深色检测、开机自启）；`toast`→`dx_shell::show_balloon` 原生气泡（`tray.rs` NIF_INFO/NIM_MODIFY）；`open_url`/`open_dir`→`ShellExecuteW`；`dx-shell/gui.rs` 内部日志降为 debug；`dx-media` 子进程（ffmpeg/adb/DroidCapture）由既有隐藏标志覆盖。证据：uac-extend `new_processes` 后代仅 conhost/msedgewebview2/adb/DroidCapture/pnputil/reg（reg 为启动时隐藏子进程），`no_console_windows=[]`、`no_shell_children=[]`，`new_windows` 仅 DroidExtend 与 Tao 线程事件窗口；native_verbose 审计 869 次采样 `bad_windows=[]`、`bad_procs={}`，后代 adb/conhost/droidcapture/ffmpeg/msedgewebview2/reg/schtasks，可见应用窗口仅 DroidExtend 与 Tao 事件窗口；`probe_verbose2`/`probe_native_verbose` 均验证无壳窗口。 | PASS | VDD 安装/卸载仍调用 PowerShell 脚本，但隐藏执行（无窗口）；`tools/vdd_install_cmd.bat` 仅作为手动备用。 |
| 3. 日志简洁默认/完整日志可选/本地时间/无级别/原生气泡/文档更新 | `clock.rs` `format_local_log_timestamp/time`（Win32 `FileTimeToLocalFileTime`+`FileTimeToSystemTime`，失败回退 UTC）；`log.rs` `LogOptions.local_time/show_level` + `Logger::set_min_level/set_show_level` 原子切换；`gui.rs:472-502` `Shared::log` 简洁模式丢弃 `level==debug` 与 `msg.starts_with("  [")` 诊断行；`GuiBackend::new` 简洁→`min_level=Info, show_level=false`、完整→`Debug, show_level=true`；`apply_log_settings`（gui.rs:725-732）与 `set logVerbose`（gui.rs:1398/1415-1451）热切换并写日志；`settings.rs` `log_verbose` 默认 false（`KNOWN_KEYS` 48、`FROZEN_KEYS` 44 不变）；`bridge.rs` `SET_FIELD_NAMES` 加 `logVerbose`；`web/app.js` 启动与退出页「完整日志（包含诊断和鼠标绘制细节）」checkbox；assets about/changelog/manual 中英文更新（about 去 Python/pywebview；changelog 增 v3.1.0 条目；manual 说明后台隐藏执行与备用 bat）；README 更新 3.1.0 说明；版本 3.1.0 / versionCode 79 / ISS `AppVer 3.1.0`。证据：`probe_verbose2_run6.log` 28/28（简洁启动本地时间且无级别/无 debug；切完整出现 `[INFO]` 与 decoder details；切回恢复简洁；重启后保持完整日志）；`native_verbose.json` 34/34（简洁无 `[native]`/pointer shape/级别；完整有 `[INFO] [native] adapter/output/duplication` 与 `pointer shape: type=2 41x39 …`；gdigrab 简洁隐藏 ffmpeg 无壳窗口）。 | PASS | 见 MINOR-1（CLI Logger 仍 UTC+[INFO] 写同一日志文件）、MINOR-2（全量 e2e 在旧 exe 上）。 |

## 4. 代码审查发现

### MAJOR

**MAJOR-1（门禁测试失败，非运行时缺陷）** `rust/xtask/src/release.rs:2703`（`release::tests::set_version_updates_every_literal_and_passes_check`）
- 证据：`D:\probe_test\stage13\gates\tests.log`（2026-12-20 02:45:49）：`assertion left == right failed, left: 2, right: 0`；`failures: release::tests::set_version_updates_every_literal_and_passes_check`；`test result: FAILED. 86 passed; 1 failed`；`tests_exit=101`。
- 原因：该测试把当前工作区复制为夹具后调用 `set_version(root, bump_version(base, "patch"))`，再断言 `Cargo.lock` 中旧版本字面量出现 0 次（`release.rs:2703`）。但 `rust/Cargo.lock:2247` 的 `webkit2gtk` 与 `:2271` 的 `webkit2gtk-sys` 第三方包版本恰为 `3.1.0`，与本次工作区版本号 3.1.0 相同，`set_version` 只重写工作区成员条目，故残留 2 处 → 断言失败。3.0.2 时不会触发，本次版本号选择暴露了该测试的脆弱性。
- 影响：运行时功能与三条用户需求不受影响；但“全量测试通过”门禁为 FAIL，任何基于全绿测试的发布声明不成立。
- 建议：把断言限定为工作区成员（如解析 lock 的 `[[package]]` 仅匹配 `dx-*`/`xtask`），或在发布说明中如实注明该门禁项失败原因并安排修复；不涉及产品代码改动。

### MINOR

**MINOR-1** `rust/dx-app/src/cli.rs:465`（CLI Logger 选项）
- 证据：CLI 子命令创建的 `Logger` 仍使用默认 `LogOptions`（UTC 时间、`show_level=true`），且与 GUI 共用同一日志文件。
- 影响：在 GUI 已切为简洁日志后，若再执行 CLI 子命令（如 `--fix-display`、诊断类命令），同一日志文件会混入 UTC 时间与 `[INFO]` 级别行，与“简洁模式本地时间、无级别”略有出入；仅影响日志观感，不影响功能与 GUI 日志本身。
- 建议：后续给 CLI Logger 也传 `local_time: true`，并按设置决定 `show_level`（或 CLI 日志写到独立文件）。

**MINOR-2** 证据边界：最终 exe 未重跑全量 e2e
- 证据：`real-full-3.1.0-final.log` 的 163/163（00:51–00:56）对应 exe `dbd93291…`，早于 `dx-shell/src/bridge.rs`（01:02:57）与 `dx-display/src/vdd.rs`（01:20:39）的最终修改；最终 exe `a3d1daaf…`（dist/dx-app-3.1.0.exe，02:24:13，4,901,888 B）由 `probe_verbose2`（28/28）、`probe_native_verbose`（34/34）、`uac-extend`（21/22 + 手动关窗 5/5）覆盖，但未重跑 163 项 mirror/auto/ui 全量 e2e。
- 影响：最终 exe 与全量 e2e 之间存在覆盖缺口；鉴于差异仅涉及 logVerbose bridge 与 vdd.rs 隐藏执行，风险有限，但应在发布说明或后续补跑中如实体现。
- 建议：发布后补跑一次最终 exe 的全量 e2e，或至少补跑 mirror+ui 子集。

### OBS / NIT

- **OBS-1** `uac-extend/result.json` 唯一 FAIL `wm_close_exit`：非提权探针 `PostMessageW(WM_CLOSE)` 被 UIPI 拦截，属预期；用户手动点 X 后 `close-result.json` 5/5 PASS（关闭 140.85s、无 UAC、VDD 释放 monitors=1、无残留进程）。
- **OBS-2** `clock.rs` 使用 `FileTimeToLocalFileTime`：历史时刻会按当前夏令时偏置换算，实时日志无影响；非 Windows 平台回退 UTC。
- **OBS-3** README/README.en.md 已更新 3.1.0（含 UAC 只弹一次、非提权模式、日志变化说明）；其中 Python/pywebview 字样均为历史说明（“3.0.0 起不再需要”/回退 2.4.9），不构成旧描述残留。
- **OBS-4** `about_zh.txt` 原文首行仍为 `v2.4.9 (2026-11-30)` 占位（运行时应由 VERSION 替换，未在 UI 中独立核实替换结果）；第三方组件列表已无 Python/pywebview。
- **NIT-1** `vdd.rs` 的 `run_ps_file` 在失败时读取日志后 `remove_quiet(log_path)`，排障时临时脚本日志不保留；可接受。

## 5. 证据审查发现

| 证据 | 核对结果 |
| --- | --- |
| `uac-extend/result.json`（21/22） | 与声明一致：`consent_episodes=1`（[23632]），`after_stream=0`，`no_uac_during_shutdown=0`，elevated pid 6412，launcher exit 0，`no_console_windows=[]`，`no_shell_children=[]`，`stream_started_extend`/`phone_first_frame_rendered`/`display_vdd_enabled`/`phone_screenshot_nonblank`(3200x2136, 4,025,039 B) 均 PASS；`new_processes` 无 powershell.exe/cmd.exe；唯一 FAIL `wm_close_exit` 已解释。`host-run.log` 时间线与 JSON 一致（02:17:21 启动 → 02:17:24 拓展屏就绪 → 02:17:31 采集/编码 → 02:21:58 停流禁用节点 → 02:22:01 退出）。 |
| `close-result.json`（5/5） | 与声明一致：`window_closed_by_user`（140.85s）、`no_uac_on_close`（consent 0）、`log_clean_shutdown`、`vdd_released_after_quit`（monitors 2→1, ours 1→0, node problem=22）、`no_leftover_capture_or_consent=[]`。 |
| `probe_verbose2_run6.log`（28/28） | exe sha256 `a3d1daaf…`（最终 exe）；简洁启动本地时间、无级别、无 shell debug；切完整有 `[INFO]`/decoder details；切回简洁恢复；重启后保持完整日志（持久化）。 |
| `probe_native_verbose_run2.log` + `native_verbose.json`（34/34） | 最终 exe `a3d1daaf…`；native 简洁无 `[native]`/pointer shape/级别；完整有 `[native] adapter/output/duplication` 与 `pointer shape: type=2 41x39 pitch=164 bytes=6652 hotspot=3,3`；gdigrab 简洁无壳窗口；审计 869 采样 `bad_windows=[]`、`bad_procs={}`。 |
| `real-full-3.1.0-final.log`（163/163） | 内容真实、分阶段 PASS（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22），但 exe 为 `dbd93291`（旧），见 MINOR-2。 |
| exe/Setup 哈希 | `dist/dx-app-3.1.0.exe` = `A3D1DAAF39D98876…` 4,901,888 B（02:24:13）；`dist/DroidExtend.apk` = `628D1270A7879EBC…` 157,987 B（02:24:12）；`dist/DroidExtend-Setup-3.1.0.exe` = `9FD2546D7CBF24C5…` 28,169,304 B（02:24:31，与 build-all.log 记录一致），但该 Setup 早于 README 最终更新，**README 定稿后重建的最终 Setup 未核实**。`stage13\DroidExtend.exe` 与 `stage11-e2e\stage\DroidExtend.exe` 均为 `A3D1DAAF…`。 |
| `stability40\stability-status-stopped.json` | 因用户要求提前停止：`elapsed_s=1260`（planned 2400），samples 43，`alive=true`、`window_alive=true`，RSS 27.15 MB、CPU 0.94%，4 次交互 ok（含 1200s about_open_close 截图非空白）；无最终 `stability.json`/`STABILITY.md`。 |
| 门禁 `gates\`（02:45–02:46 生成） | `fmt_exit=0`；`clippy_exit=0`（`-D warnings`，Finished）；`verify_exit=0`（`version check: PASS (3.1.0, versionCode 79, 24 literals checked)`）；`tests_exit=101`（MAJOR-1）；`xtask-check.log`（207,862 B，mtime 02:46:16）未逐项核对退出码；英文环境门禁日志未在 `gates\` 中见到。 |

## 6. 门禁状态

| 门禁 | 状态 |
| --- | --- |
| `cargo fmt --check` | PASS（`gates\fmt.log` `fmt_exit=0`） |
| `cargo clippy --offline --workspace --all-targets -- -D warnings` | PASS（`gates\clippy.log` `clippy_exit=0`；verifier 独立运行 `cargo clippy --offline --workspace --all-targets` 同样无警告 Finished） |
| `cargo xtask verify-version` | PASS（3.1.0 / versionCode 79 / 24 literals） |
| `cargo test --offline --workspace` | **FAIL**（exit 101；`xtask` `release::tests::set_version_updates_every_literal_and_passes_check` left 2 / right 0；86 passed, 1 failed）——见 MAJOR-1 |
| `cargo xtask check`（`gates\xtask-check.log`） | 文件已生成（02:46:16），verifier 未核对最终退出码/结论，标为待确认 |
| 英文环境检查 | 未在 `gates\` 中见到，标为未完成/待补 |

## 7. 未验证项 / 边界

- 40 分钟稳定性测试未跑完（提前停止于 21 分钟，仅完成 4 次交互），不能宣称通过完整 40 分钟稳定性。
- 最终 exe `a3d1daaf…` 未重跑 163 项全量 e2e（见 MINOR-2）。
- README 定稿后重建的最终 Setup 未核对哈希；`gates\xtask-check.log` 的结论未核对；英文环境门禁未见日志。
- 非管理员/取消/失败路径（`--no-elevate`、`DX_NO_ELEVATE`、`EXIT_ADMIN_REQUIRED=2`、取消弹窗退出码 1）以代码审查与离线单测确认，未做真机全流程验证（避免触发 UAC/交互）。
- `about_zh.txt` 运行时版本号替换结果未在 UI 中独立核实（原始文件首行是 v2.4.9 占位符）。
- 安装器 `PrivilegesRequired=admin` 的安装 UAC 行为未在本次真机探针中重复验证（属既有设计，ISS 仅 AppVer 改为 3.1.0）。
- 未检查真机 UI 里「完整日志」勾选框的实际渲染截图（仅通过 probe_verbose2 的 bridge/设置读写与日志输出间接验证）。

## 8. 建议

1. 发布前处理 MAJOR-1：修正 `xtask` `set_version` 测试对 `Cargo.lock` 的断言（仅校验工作区成员），或明确记录该测试失败为已知的版本号碰撞问题；不要用跳过测试的方式掩盖。
2. 在发布说明/证据索引中如实写明：40 分钟稳定性测试提前终止（21 分钟）、最终 exe 未重跑全量 e2e、最终 Setup 需在 README 定稿后重建并记录哈希。
3. 发布后补跑最终 exe 的全量 e2e 与完整 40 分钟稳定性测试，并给 CLI Logger 补上 `local_time`/`show_level`（MINOR-1）。

---

## English Summary

**Overall verdict: CONDITIONAL PASS** — all three user requirements are supported by code review and on-device/probe evidence, but the release gate is not fully green: `cargo test --offline --workspace` fails (exit 101) on one `xtask` test (`release::tests::set_version_updates_every_literal_and_passes_check`, left 2 / right 0) because `rust/Cargo.lock` contains third-party `webkit2gtk` / `webkit2gtk-sys` crates whose version is literally `3.1.0` (lines 2247, 2271) and is not rewritten by `set_version`. This is a test-fixture fragility triggered by the chosen version number, not a runtime defect, but it makes a "all tests pass" claim invalid until fixed or explicitly waived.

- **Req 1 (single UAC at startup): PASS.** `win.rs::ensure_elevated` (ShellExecuteExW runas, MSVC quoting, `--no-elevate`/`DX_NO_ELEVATE`), `gui_launch_gate` (single-instance then elevate, cancel/fail MessageBox + exit 1), `cli.rs::elevate_early` for GUI and `--fix-display`, release-only elevation. Evidence: `uac-extend/result.json` consent episodes = 1 (0 after stream start, 0 at shutdown), elevated pid 6412, launcher exit 0; `close-result.json` 5/5 PASS with no UAC on manual close.
- **Req 2 (no visible PowerShell/cmd/console windows): PASS.** `vdd.rs` uses native `pnputil` + hidden `CREATE_NO_WINDOW` PS script; `hidden_command` for `reg`/`schtasks`; native tray balloon via `dx_shell::show_balloon`; `ShellExecuteW` for URLs/folders; `dx-shell` internal logs demoted to debug. Evidence: uac-extend `no_console_windows=[]`, `no_shell_children=[]`, descendants contain no powershell/cmd; native_verbose audit 869 samples `bad_windows=[]`, `bad_procs={}`, only DroidExtend and Tao event windows visible.
- **Req 3 (concise default log, opt-in verbose, local time, no level tag, native balloon, docs): PASS.** `clock.rs` local time; `log.rs` local_time/show_level/min_level toggles; `Shared::log` drops debug and `  [` diagnostic lines unless verbose; `log_verbose` persisted in settings (KNOWN_KEYS 48, FROZEN 44); bridge `logVerbose`; `app.js` checkbox; assets/README updated for 3.1.0. Evidence: `probe_verbose2` 28/28 (toggle + restart persistence), `probe_native_verbose` 34/34 (concise vs `[INFO]` + `[native]`/pointer shape only in verbose; gdigrab hidden).
- **Findings:** MAJOR-1 (gate test failure above); MINOR-1 (CLI `Logger` still uses UTC + `[INFO]` level in the shared log file, `rust/dx-app/src/cli.rs:465`); MINOR-2 (`real-full-3.1.0-final.log` 163/163 was run on earlier exe `dbd93291`, not the final `a3d1daaf`); OBS: `wm_close_exit` FAIL is expected UIPI behavior (manual close verified 5/5); `FileTimeToLocalFileTime` uses current DST bias; Setup `9FD2546D…` predates final README, rebuild not verified.
- **Incomplete due to user's stop request:** 40-minute GUI stability test stopped at 1260 s / 2400 s (21 min, 43 samples, alive, RSS 27.15 MB, 4 interactions ok); full e2e not re-run on final exe; final Setup hash after README rebuild, `gates/xtask-check.log` verdict, and English-locale gate not verified; verifier was still finishing when this report was cut off.
- **Recommendations:** fix the `xtask` test lockfile assertion (or explicitly document it), state the shortened stability run and e2e coverage gap in release notes, and re-run the full e2e + 40-min stability after release; add `local_time`/`show_level` to the CLI logger.
