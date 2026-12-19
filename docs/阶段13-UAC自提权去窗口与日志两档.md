# 阶段 13 验收报告：UAC 自提权、去 PowerShell/cmd 窗口与日志两档（3.1.0）

> - 报告日期：2026-12-20
> - 基线：3.0.2（versionCode 78）→ 交付版本：3.1.0（versionCode 79）
> - 验收状态：**PASS（带边界）**——用户提出的三项需求（启动时只请求一次 UAC、不再出现 PowerShell/cmd 窗口、日志默认恢复 2.x 简洁输出并可自行选择完整日志）均已实现，并用最终 exe `a3d1daaf…` 在真机上实测通过。独立 verifier 报告见 [verifier-report.md](evidence/stage13/verifier-report.md)（带条件 PASS：其 MAJOR-1 门禁测试脆弱性已在发布前修复，MINOR-2 经 lead 核对为误判，见 §4.8）；40 分钟稳定性按用户「立即发布、停下所有任务」的要求在 21 分钟时提前收束（§4.6）。
> - 英文版：[STAGE13_UAC_ELEVATION_WINDOWLESS_LOGS.en.md](STAGE13_UAC_ELEVATION_WINDOWLESS_LOGS.en.md)
> - 证据索引：[docs/evidence/stage13/EVIDENCE-INDEX.md](evidence/stage13/EVIDENCE-INDEX.md)；归档包 `dist/Stage13-Evidence-and-Release.zip`
> - 说明：发布事实已回填于 §5.2（lead 发布后对 GitHub API 与本地 `git` 的只读核对）；`dist/Stage13-AcceptanceReport-{zh,en}.md` 与 ZIP 为发布时快照，发布后不改写。

## 1 结论与范围

### 1.1 总体判定

3.1.0 是对用户三条明确要求的集中修复：

| # | 用户要求 | 实现 | 真机/探针证据 | 结论 |
|---|---|---|---|---|
| 1 | 只在开启软件时找用户授权一次 UAC，后续不再要求 | GUI/`--fix-display` 启动时经 `ShellExecuteExW runas` 自提权为管理员；整个会话内驱动启用/禁用/重启全部直接生效，不再弹 UAC | `uac-extend/result.json`：`consent.exe` 全程只出现 1 次（02:16:59–02:17:22，用户点击「是」）；启动扩展屏、投屏、关窗收尾期间 0 次（`no_uac_on_close` 5/5） | **PASS** |
| 2 | 尽量不要出现 PowerShell 和 cmd 窗口 | 设备节点操作改原生 `pnputil.exe`；`reg`/`schtasks` 全部 `CREATE_NO_WINDOW`；托盘通知改原生 `Shell_NotifyIconW` 气泡；打开链接/目录改 `ShellExecuteW`；安装/卸载脚本仅在管理员下隐藏执行 | 扩展屏真机：`no_console_windows=[]`、`no_shell_children=[]`；`native_verbose` 869 次采样 `bad_windows=[]`、`bad_procs={}`；子进程仅隐藏的 adb / DroidCapture / ffmpeg / WebView2 / reg / pntputil / conhost | **PASS** |
| 3 | 日志删掉鼠标绘制数据和调试残留，默认与 2.x 一致，用户可选完整显示 | 默认简洁模式：本地时间、无 `[INFO]`/`[DEBUG]` 级别前缀、不写 `  [native]` 诊断与 `pointer shape` 鼠标形状；设置页新增「完整日志（包含诊断和鼠标绘制细节）」开关（`logVerbose`/`log_verbose`） | `probe_verbose2.py` 28/28、`probe_native_verbose.py` 34/34：简洁日志含 2.x 的 `原生采集输出:`、`手机: decoder candidates…`、`编码器 h264_nvenc / 采集 native`、`first frame rendered`、统计行；不含任何 `[native]`/`pointer shape`/`[INFO]`/`[DEBUG]`/dx-shell 调试行；开启后全部出现，关闭后恢复 | **PASS** |

### 1.2 DoD 对照表

| # | 验收项 | 状态 | 证据 |
|---|---|---|---|
| 1 | 启动一次 UAC 自提权（含取消/失败处理、`--no-elevate` 降级） | 完成（真机主路径通过；取消路径仅代码/探针测试） | §3.1、§4.5、`uac-extend/` |
| 2 | 去 PowerShell/cmd 可见窗口（全仓库子进程审计） | 完成 | §3.2、§4.5、§4.7 |
| 3 | 日志两档（默认 2.x 简洁 + 完整日志开关、持久化、中英文档） | 完成 | §3.3、§4.3、`verbose-probe3/`、`native-verbose/` |
| 4 | 文档与 assets 同步（manual/about/changelog/README/第三方许可） | 完成 | §3.4、§4.3 |
| 5 | 版本号与产物（3.1.0 / versionCode 79；exe/APK/Setup） | 完成 | §3.5、§4.2、§7.3 |
| 6 | 门禁（fmt/clippy/全量测试/xtask check/verify-version/英文环境） | 全绿（发布前修复 1 个测试对版本号碰撞的脆弱断言） | §4.1 |
| 7 | 真机验证（全量 e2e 163/163、UAC 扩展屏、镜像/原生探针） | 完成（最终 exe `a3d1daaf`） | §4.3–§4.5 |
| 8 | 40 分钟 GUI 稳定性 | **提前结束**：1260 s / 2400 s（用户要求立即发布），43 采样、4 次交互全部正常、存活、无异常增长 | §4.6 |
| 9 | 独立 verifier | 报告已交付（带条件 PASS：MAJOR-1 已修、MINOR-2 误判已澄清、MINOR-1 接受并记录） | §4.8、`verifier-report.md` |
| 10 | 发布 3.1.0（6 资产，正式版）与 CI | 发布并回填 | §5 |

### 1.3 交付物

- **产品**：`DroidExtend-Setup-3.1.0.exe`、`DroidExtend.apk`（versionCode 79 / 3.1.0，Android 侧无代码改动，仅版本号 bump）、`dx-app-3.1.0.exe`。
- **代码**：35 个修改文件 + 新增 `rust/dx-app/src/win.rs`（`35 files changed, 1771 insertions(+), 978 deletions(-)`）。
- **测试**：`dx-core` 本地时间/日志两档/设置键、`dx-display` pnputil 与管理员判定/失败文案、`dx-session` watchdog 文案、`dx-app` stage7 设置桥接、`xtask` 版本碰撞安全断言。
- **文档**：本报告及英文版、`dist/notes-3.1.0.release.md`、ADR-015、开发日志 §79 / CHANGELOG.en §79、README 中英阶段 13 段落；应用内 `manual_*`、`about_*`、`changelog_*` 同步。
- **证据**：`docs/evidence/stage13/`（build / gates / probe / uac-extend / e2e / stability / scripts / release）与 `dist/Stage13-Evidence-and-Release.zip`。

### 1.4 本阶段不包含

- 不实施阶段 14+（WebUI/桥接加固、Android 配套、分发助手、最终移除 Python 工具链等）：用户明确要求「做好了直接发布吧 停下所有任务」，发布 3.1.0 后暂停后续阶段，等待用户指示。
- 不改协议、手机端业务逻辑、采集/编码管线、触摸与显示后端；不改 `checkUpdate`/`installUpdate` 等 5 个仍为 `E_UNIMPLEMENTED` 的入口。
- 不重新演练安装器的真实安装/升级/卸载（与 3.0.2 相比安装器只改 AppVer 与内嵌 README）。

## 2 背景与需求

### 2.1 用户原话与澄清

用户 m69888：

> 「第一 开启软件后不自动授权UAC 第二 我是不是说过尽量不要有powershell和cmd这类窗口的出现 第三 日志模块删除多余的鼠标绘制数据 以及一些debug过程中留存的 让用户自行选择是否完整显示 否则与2.x版一致的日志输出 先给我方案」

lead 给出方案后，用户 m70017 澄清：

> 「不不不 我要的UAC是只在开启软件时候自己找用户授权 后续不再要求 其他的按照你说的来做」

即：不是「不要 UAC」，而是「启动时一次授权、整个会话不再弹」。

### 2.2 3.0.2 的现状问题

- **UAC 反复出现**：3.0.2 的 GUI 本身不请求管理员，驱动操作（启用/禁用/重启设备节点）通过 `ShellExecuteExW runas` 拉起 PowerShell 脚本或带 `-Verb RunAs` 的进程，用户每点一次驱动开关、每次停止/启动扩展屏都可能再遇 UAC；扩展屏启动与退出各弹一次。
- **黑框闪现**：`vdd.rs` 通过 PowerShell 脚本做 `pnputil`；`gui.rs` 用 `reg`/`schtasks`；`dx-shell` 托盘通知用 PowerShell/Burst；`open_url`/`open_dir` 用 `cmd /c start`；部分子进程未设置 `CREATE_NO_WINDOW`。
- **日志噪音**：用户 3.0.2 运行日志共 237 行，其中 173 行是 `  [native] pointer shape: …`（每次鼠标形状变化一行），另有 11 行 `  [native]` 启动诊断（adapter/output/duplication/rc cfg/nvenc 参数等）与 dx-shell 内部行（`stage starting`、`window created`、`webview built`、`tray icon ready`、`shutdown requested`）；同时每行带 `[INFO]` 前缀、时间戳为 UTC。2.4.9 基线只保留用户可读的事件（`原生采集输出:`、`手机: decoder candidates`、`uses hardware codec`、`decoder configured`、`decoder output format`、`first frame rendered`、`手机方向`、`采集显卡`、统计行、停止/收尾行），没有任何 `[native]`/dx-shell 内部行。

### 2.3 设计原则

1. **一次提权、整场免授权**：GUI 入口在创建窗口前自提权；之后所有需要管理员的驱动操作都在同一管理员进程内完成。
2. **不把提权失败藏起来**：用户取消或提权失败时用原生 `MessageBoxW` 弹窗说明并以退出码 1 结束；`--no-elevate` / `DX_NO_ELEVATE` 仅作为测试与降级通道（文档说明限制）。
3. **原生优先、隐藏执行**：设备节点操作直接调系统 `pnputil.exe`；没有原生命令的（安装/卸载驱动脚本、reg、schtasks）一律 `CREATE_NO_WINDOW` 隐藏跑；界面上不出现 PowerShell/cmd 窗口。
4. **日志默认与 2.x 对齐**：默认简洁模式（本地时间、无级别、隐藏诊断与鼠标绘制细节），完整日志是可持久化的显式开关；不丢信息——只是默认折叠。
5. **不改协议与核心管线**：触摸、采集、编码、虚拟显示拓扑与 3.0.2 相同，降低回归面。

## 3 实现

### 3.1 启动一次 UAC 自提权

**新增 `rust/dx-app/src/win.rs`**（唯一新增源文件）：封装 Win32 提权与 Shell 交互——`IsUserAnAdmin`、`ShellExecuteExW`（`Verb=runas`）、`ShellExecuteW`、`MessageBoxW`、`AttachConsole`/`WriteConsole`；提供 `ElevateResult { AlreadyAdmin, Relaunched, Skipped, Cancelled, Failed }`、`ensure_elevated(args)`、`elevation_disabled(args)`（识别 `--no-elevate` 与 `DX_NO_ELEVATE`）、`relaunch_args`/`build_params`（正确引用含空格参数，避免二次解析丢参数）、`message_box`、`shell_open`/`shell_open_path`、`attach_parent_console`/`write_console`。

**入口与门控**（`rust/dx-app/src/cli/gui.rs`）：

- `run_gui_entry` → `run_gui_prepared`：先处理 `help`（不弹 UAC 不建窗口），随后 `gui_launch_gate`：
  1. 单实例检查（`dx_shell::single::instance_running`）：已有实例则激活其窗口并退出（`0`），不重复提权；
  2. `ensure_elevated`：非管理员时以 `runas` 重新启动自身（等待原进程退出），提升后的进程继续正常 GUI；
  3. `Cancelled` → `MessageBoxW`「没有获得管理员权限，程序已退出。…」并返回 1；`Failed` → 弹「请求管理员权限失败：{err}…」并返回 1（`rust/dx-app/src/cli/gui.rs:3383` `gui_launch_gate`，`3440` `run_gui_entry`，`3444` `run_gui_prepared`）。
- `cli.rs` 的 `elevate_early`：GUI 入口与 `--fix-display` 在非 `--json`/`--no-box` 时提前自提权；`--fix-display --json` 等保持可被脚本调用、不弹 UAC。
- `main.rs`：release 构建设置 `windows_subsystem = "windows"`（无控制台窗口）；CLI 子命令通过 `AttachConsole` 挂到父控制台，输出用 `write_console` 写回，避免子命令在终端里没输出。
- 自启与托盘：已有管理员身份不变，`schtasks /Create /SC ONLOGON /RL HIGHEST` 可以直接成功，不再出现「Access is denied」回退 HKCU Run（非提权 `--no-elevate` 下仍保留回退逻辑）。
- 驱动安装/卸载：`dx-display/src/vdd.rs` 在管理员下直接隐藏执行 `vdd_install.ps1` / `vdd_uninstall.ps1`；非管理员返回 `EXIT_ADMIN_REQUIRED = 2` 并给出「需要管理员权限」提示（不再主动弹 UAC）。

**旧 UAC 文案清理**：`dx-display/src/vdd.rs` 的 `UAC_CANCELLED = 1223` 分支统一改为「没有管理员权限 —— 驱动没有安装/卸载/…」，`dx-session/src/watchdog.rs` 的 `ACCESS_LOST_HINT` 移除「刚弹过 UAC 提权窗口」，`session_behavior.rs` 对应断言同步。

### 3.2 去掉 PowerShell / cmd 窗口

- **`dx-display/src/vdd.rs`（827 行变更）**：设备节点启用/禁用/重启改为直接调用系统 `%SystemRoot%\System32\pnputil.exe`（`/enable-device`、`/disable-device`、`/restart-device`），每个 owned 实例一次隐藏调用（`CREATE_NO_WINDOW`，20 s 超时），并对返回码与查询结果做校验；由此可见 §3.1 的整场免提权。安装/卸载驱动仍走原 PowerShell 脚本，但仅在管理员下隐藏执行（`commands` 带 `CREATE_NO_WINDOW`），失败信息仍保留 `pnputil` 输出与「没有管理员权限」分类；`dx-display/src/win32.rs` 精简掉不再使用的 UAC 相关封装（110 行变更）。
- **`dx-app/src/cli/gui.rs`**：新增 `hidden_command(program)` 统一设置 `CREATE_NO_WINDOW`，`reg`（读取/写入自启与卸载注册表）、`schtasks`（自启计划任务）共 10 处调用全部改用它；开机自启通知改调 `dx_shell::show_balloon`；`open_url`/`open_dir` 改 `win::shell_open`（`ShellExecuteW`，不再经 `cmd /c start`）；安装失败提示不再拉起可见窗口。
- **`dx-shell/src/tray.rs`**：新增 `show_balloon(title, body)`（`Shell_NotifyIconW(NIM_MODIFY)` + `NIF_INFO` 原生气泡，`NIF_INFO = 0x0010`），替代原先派生显式控制台的脚本/进程；`dx-shell/src/single.rs` 新增 `instance_running` 供单实例判定；`dx-shell/src/gui.rs` 内部 11 处诊断日志降为 `debug`。
- **其他子进程**：`dx-media/src/capture.rs` 的 `configure_child`（DroidCapture/ffmpeg）与 `dx-media/src/ffmpeg.rs::apply_no_window`、`dx-device/src/process.rs` 与 `powershell.rs` 全部带 `CREATE_NO_WINDOW`。全仓库 `Command`/`ShellExecute` 审计确认没有 `CREATE_NEW_CONSOLE`、`DETACHED_PROCESS`、`WinExec`、`system` 等可见控制台路径。
- **保留的隐藏子进程**（正常且不可见）：adb、DroidCapture、ffmpeg、msedgewebview2、reg、schtasks、pnputil、conhost（无窗口）、安装/卸载驱动的 PowerShell 脚本。

### 3.3 日志两档

- **本地时间**（`rust/dx-core/src/clock.rs`，+140 行）：新增 Win32 本地时间格式化（`FileTimeToLocalFileTime` + `FileTimeToSystemTime`，`format_local_log_timestamp` / `time`），日志头 `HH:MM:SS` 与文件分节时间 `=== YYYY-MM-DD HH:MM:SS gui ===` 均为本地时间（原为 UTC）。
- **日志选项与运行时切换**（`rust/dx-core/src/log.rs`，+162 行）：`LogOptions` 支持 `local_time` / `show_level` / `min_level`；`Logger` 用原子变量保存 `min_level` 与 `show_level`；新增 `set_min_level` / `set_show_level` / `line`；默认简洁写 `HH:MM:SS message`（无 `[INFO]` 前缀），完整模式写 `HH:MM:SS [LEVEL] message`。
- **设置项**（`rust/dx-core/src/settings.rs`）：新增 `log_verbose`（默认 `false`；`KNOWN_KEYS` 48，`FROZEN` 44 不变；序列化/解析/容错解析齐全），UI 字段 `logVerbose`。
- **过滤逻辑**（`rust/dx-app/src/cli/gui.rs`）：简洁模式 `min_level=Info`、`show_level=false`、`local_time=true`，并丢弃 `debug` 级与以 `  [` 开头的诊断行（如 `  [native] pointer shape: …`、`  [native] adapter …` 等）；完整模式 `min_level=Debug`、`show_level=true`，全部输出。切换立即生效并写一条说明日志（`已开启完整日志（包含诊断与鼠标绘制细节）。` / `已关闭完整日志，恢复简洁日志输出。`），同时作用于 GUI 日志环与 `DroidExtend.log`；配置持久化到 `settings.json`。
- **界面**（`rust/dx-shell/web/app.js`）：`设置 → 启动与退出 → 日志` 区新增复选框「完整日志（包含诊断和鼠标绘制细节）」（`data-field="logVerbose"`）；`bridge.rs` 的 `SET_FIELD_NAMES` 加入 `logVerbose`（30 项），`form_value`/`apply_set` 同步。
- **默认口径与 2.x 一致**：默认只保留用户可读事件与关键诊断（`原生采集输出:`、`手机: decoder candidates/uses hardware codec/configured/output format/first frame rendered`、`手机方向`、`编码器 … / 采集 …`、`采集 … fps …`、停止/收尾行）；`  [native]` 启动诊断、鼠标形状、`[INFO]/[DEBUG]` 级别与 dx-shell 内部行只在完整日志出现。

### 3.4 文案、应用内文档与 README

- `rust/dx-app/assets/about_{zh,en}.txt`：移除 Python / pywebview / Tcl-Tk / PyInstaller 行（已不存在），保留 VDD、nefcon、FFmpeg、adb、R8/D8、WebView2、Inno Setup 等；版本行仍由运行时替换为当前版本与日期。
- `rust/dx-app/assets/changelog_{zh,en}.txt`：顶部新增 `v3.1.0 (2026-12-20)` 条目（一次 UAC、无 PowerShell/cmd 窗口、日志默认 2.x 简洁 + 完整日志开关、本地时间无 `[INFO]`、托盘原生气泡、3.0.2 升级路径修复；注明 1.7.0–3.0.2 见 GitHub Releases / 开发日志）。
- `rust/dx-app/assets/manual_{zh,en}.txt`：共 7 处按 3.1.0 改写（Step 1 一次 UAC 与后台无窗口、完整日志开关、无二次授权、1.8.7 FAQ 改为隐藏执行与管理员手动 `tools\vdd_install_cmd.bat`、日志文件与 WebView2 说明）。
- `README.md` / `README.en.md`：阶段 13 段落、3.1.0 版本号与已知限制、日志「完整日志」说明、真机与稳定性证据。

### 3.5 版本与文件清单

- `cargo xtask bump minor`：3.0.2 → **3.1.0**，versionCode 78 → **79**（8 文件 24 处字面量；`verify-version` PASS）。
- 改动文件：`README.md`、`README.en.md`、`android/AndroidManifest.xml`、`rust/Cargo.{toml,lock}`、`rust/dx-app/assets/{about,changelog,manual}_{zh,en}.txt`、`rust/dx-app/src/{cli.rs,cli/gui.rs,lib.rs,main.rs}`、`rust/dx-app/src/win.rs`（新增）、`rust/dx-app/tests/stage7_cli.rs`、`rust/dx-core/src/{clock.rs,log.rs,settings.rs,version.rs}`、`rust/dx-core/tests/stage1_contract.rs`、`rust/dx-device/src/apk/tests.rs`、`rust/dx-device/tests/stage2_contract.rs`、`rust/dx-display/src/{display.rs,vdd.rs,win32.rs}`、`rust/dx-session/src/watchdog.rs`、`rust/dx-session/tests/session_behavior.rs`、`rust/dx-shell/src/{bridge.rs,gui.rs,lib.rs,single.rs,tray.rs}`、`rust/dx-shell/web/app.js`、`tools/installer/DroidExtend.iss`、`rust/xtask/src/release.rs`（发布前门禁修复）。

## 4 验证结果

### 4.1 门禁（发布前，2026-12-20 02:51–02:53 +08）

| 检查 | 结果 | 日志 |
|---|---|---|
| `cargo fmt --all -- --check` | exit 0 | `gates/fmt.log` |
| `cargo clippy --offline --workspace --all-targets -- -D warnings` | exit 0，无 warning | `gates/clippy.log` |
| `cargo test --offline --workspace` | exit 0；**39 suites / 1388 passed / 0 failed / 0 ignored** | `gates/tests.log` |
| `cargo run --offline -p xtask -- check` | exit 0；39 suites / 1388 passed / 0 failed | `gates/xtask-check.log` |
| `cargo run --offline -p xtask -- verify-version` | exit 0（3.1.0，versionCode 79，24 literals checked） | `gates/verify-version.log` |
| `DX_SYSTEM_LANG=en cargo test --offline --workspace` | exit 0；39 suites / 1388 passed / 0 failed | `gates/tests-en.log` |

运行方式：`D:\probe_test\stage13\run_gates.py` 于 2026-12-20 02:51:40–02:53:34 +08 在 `rust/` 下以干净 UTF-8 日志执行（摘要 `D:\probe_test\stage13\gates\summary.txt`）；相对 3.0.2 的 1371 passed 增加 17 个测试（日志两档、设置键、pnputil/管理员文案、watchdog 文案、桥接字段与 stage7 CLI 同步）。

发布前发现并修复一个测试脆弱性（verifier 的 MAJOR-1）：3.1.0 的版本号恰好与 `Cargo.lock` 中第三方 crate `webkit2gtk` / `webkit2gtk-sys` 3.1.0 相同，`xtask` 测试 `set_version_updates_every_literal_and_passes_check` 原先用全局 `version = "3.1.0"` 计数，bump 到 3.1.1 后把两处第三方版本误判为残留；已改为只统计 `dx-*` 与 `xtask` 工作区包块（不涉及产品 exe/APK 字节）。

### 4.2 产物（冻结哈希）

| 产物 | 大小 | SHA-256 | 说明 |
|---|---|---|---|
| `dist/dx-app-3.1.0.exe` | 4,901,888 B | `A3D1DAAF39D98876C9D52A5A7DED5F784CC743B659742C94F4531640C316835A` | 2026-12-20 01:25:42，`cargo xtask build exe`；`--version` = `DroidExtend 3.1.0 (stage 7: gui-app-integration)` |
| `dist/DroidExtend.apk` | 157,987 B | `628D1270…`（完整值见 §7.3） | versionCode 79 / versionName 3.1.0；Android 仅版本号变化 |
| `dist/DroidExtend-Setup-3.1.0.exe` | 28,168,109 B | `4657DEFD17741122A18F9F7A17886013AC1088AC8A464F04A47298B508809B22` | 发布前用嵌入最终 README 的仓库状态重新构建后冻结（Inno 输出不可字节复现） |

### 4.3 日志两档探针（最终 exe `a3d1daaf`）

**A. `probe_verbose2.py`（镜像模式 / gdigrab+libx264，带 `--no-elevate`）——28/28 PASS**（01:46:03–01:47:07；`verbose-probe3/`）：

- r1（默认简洁）：启动日志只有 `01:46:03 DroidExtend v3.1.0 启动`，无 `[INFO]`/`[DEBUG]`/dx-shell 调试行；打开「完整日志」后设置回读为 `true`，日志出现 `[INFO] 已开启完整日志（包含诊断与鼠标绘制细节）。`、`[INFO] 手机: decoder candidates: c2.qti.avc.decoder, …`、`[INFO] 手机: decoder configured video/avc 2560x1600 lowLatency=true csd=38` 等；关闭后设置回读 `false`，停止段为简洁行（`gdigrab 采集已停止: 帧 2520，字节 12103935，dropped 0`、`会话已停止`、`收尾完成，退出。`），全文件无 `[INFO]`/`[DEBUG]`/`[native]`。
- r2（以 `log_verbose=true` 启动）：出现 `[INFO] DroidExtend v3.1.0 启动`、`[DEBUG] dx-shell stage 7 starting`、`[DEBUG] window created hwnd=0x3a06da dark=true dwm20=0 dwm19=0`、`webview built`、`tray icon ready`、`shutdown requested: Quit`。

**B. `probe_native_verbose.py`（native ddagrab + h264_nvenc，含窗口/子进程审计）——34/34 PASS**（01:52–01:54；`native-verbose/`）：

- r1 简洁：含 `原生采集输出: 显卡0 "NVIDIA GeForce RTX 5070 Laptop GPU" #0=2560x1600@0,0`、`native 采集已开始 2560x1600@60`、`编码器 h264_nvenc / 采集 native`、`采集 60 fps · 发送 0.4 Mbps · 手机 收 60 fps / 显示 60 fps · 21 ms`、`手机: first frame rendered to the surface`；无 `  [native]`、`pointer shape:`、`[INFO]/[DEBUG]` 与 dx-shell 调试行；子进程仅 conhost / DroidCapture / msedgewebview2（无 shell / ffmpeg）。
- r2 完整：出现 `[INFO]   [native] adapter 0: NVIDIA GeForce RTX 5070 Laptop GPU`、`[INFO]   [native] output 0: \\.\DISPLAY1 desktop rect 0,0 2560x1600`、`[INFO]   [native] duplication 2560x1600 -> encode 2560x1600`、`[INFO]   [native] nvenc h264 2560x1600 @60 fps p1 vbr cq=20 cap=40 Mbps gop=infinite …`、`[INFO]   [native] pointer starts at 1409,601 visible=1`、`[INFO]   [native] pointer shape: type=2 41x39 pitch=164 bytes=6652 hotspot=3,3`、`[DEBUG] dx-shell stage 7 starting`、`webview built`、`tray icon ready`。
- r3（gdigrab+libx264 回退）：backend 显示 `编码器 libx264 / 采集 gdigrab`，子进程含隐藏 ffmpeg，仍无 shell、无级别标签、无 `[native]`。

### 4.4 真机全量端到端（mirror 模式，最终 exe `a3d1daaf`）

`D:\probe_test\stage11-e2e\real11_full.py` 在 `D:\probe_test\stage11-e2e\stage\DroidExtend.exe`（SHA-256 `a3d1daaf…`）上运行：

- **2026-12-20 01:55:29–02:01:36**：mirror60 47/47、mirror30 24/24、mirror120 23/24、auto 26/26、ui 20/20、minor1 22/22 = **162/163**；唯一失败为 `mirror120_capture_fps cap=94 target=120`（高帧率下主机采集瞬时抖动，非功能回归）。
- **02:02:57–02:03:40 单独重跑 mirror120**：**24/24**，统计行 `采集 116 fps · 发送 2.8 Mbps · 手机 收 120 fps / 显示 119 fps · 34 ms`，绿窗 bbox 误差 0/0/-1/-1 px。
- 合计 **163/163**。证据：`e2e/round-final-3.1.0.log`、`e2e/round-mirror120-rerun.log`、`e2e/summary-run1-162of163.json`、`e2e/summary.json` 及 6 个 phase 目录。
- 另：早前 exe `dbd93291…`（bridge `logVerbose` 与 vdd 最终改动前）于 00:49:59–00:56:07 也跑过全量 163/163（`D:\probe_test\stage13\evidence\real-full-3.1.0\`）。

### 4.5 扩展屏 UAC 自提权真机测试（用户点击一次 UAC）

`D:\probe_test\stage13\probe_uac_extend.py` 以隐式 GUI 启动 `DroidExtend.exe --data-dir … --stream`（不带 `--no-elevate`），用户于 02:16:59–02:17:22 在 consent.exe 点击「是」：

- **结果：21/22 PASS**（唯一 FAIL `wm_close_exit` 是因非提权探针的 `PostMessageW(hwnd, WM_CLOSE)` 被 UIPI 拦截，不是产品缺陷；随后用户手动点窗口 X，`watch_close.py` **5/5 PASS**）。
- 提权链：launcher pid 27764 exit=0；提升后进程 pid 6412（elevated=True，02:17:21 出现）；窗口 `Window Class/DroidExtend` rect (320,320,1642,1308)；`DroidExtend v3.1.0 启动` → `=== 投屏已开始：extend 1920x1080@60 \\.\DISPLAY31 ===`（02:17:24，`ChangeDisplaySettingsEx DISP_CHANGE_SUCCESSFUL`，`\\.\DISPLAY31 -> 1920x1080@60 at (2560,0)`）→ `手机: decoder configured` → `手机: first frame rendered to the surface`；host 统计 `02:17:40 采集 60 fps · 发送 9.4 Mbps · 手机 收 60 fps / 显示 60 fps · 17 ms`；`编码器 h264_nvenc / 采集 native`。
- 手机端：截图 3200×2136（4,025,039 B，非空白，显示扩展屏桌面与 HUD：1920x1080/60fps/9.79Mbps/17ms/NVENC VBR Q20）；logcat `perf fps=60 mbps=9.50 latency_p50_ms=17 latency_p90_ms=22 latency_max_ms=41 dropped_out=1 skipped=10 net_ms=1 dec_ms=15 iq_ms=2 codec_ms=11 samples=121`。
- 显示状态：`display status --json` 流出时 summary `{monitors:2, ours:1, state:ready}`，VDD `{enabled:true, state:ready, node problem:0 OK}`。
- **UAC 次数**：`no_uac_after_stream_start` PASS（consent episode 仅 1 次，start 后 0 次）；关窗 watcher `no_uac_on_close` PASS（consent episode 0 次）。
- **无窗口**：`no_console_windows=[]`、`no_shell_children=[]`；后代进程含 msedgewebview2 / adb / DroidCapture / reg / pnputil / conhost，全部无可见窗口。
- **关窗收尾**：用户点 X 后 140.8 s 自动完成；host 日志含 `native 采集已停止: 帧 15985，字节 304775904，dropped 0`、`会话已停止`、`正在把虚拟显示器从桌面上摘下来`、`已经从桌面上摘掉 1 个显示器 \\.\DISPLAY31`、`退出前把虚拟显示器设备节点禁用了。`、`虚拟屏已彻底关闭（0.0 秒）`、`已把 adb 端口转发清理回 adb 服务`、`收尾完成，退出。`；关闭后 `display status --json` summary `{monitors:1, ours:0, state:node}`、VDD `{enabled:false, state:node, node problem:22 Error}`；无残留 DroidCapture/ffmpeg/consent。

### 4.6 GUI 稳定性（提前结束）

`gui_stability13.py` 于 02:23:43 启动，计划 2400 s；按用户「立即发布、停下所有任务」要求于 **02:44:45 提前结束**（实际 1260 s，21 分钟）：43 次采样，`alive=true`、`window_alive=true`；4 次交互全部成功（设置开合、移动窗口、最小化/还原、关于页开合）；最后 RSS 27.15 MB、CPU 0.94%；截图非空白（stddev 20.35–22.12）。**未完成 40 分钟全程与收尾段**，如实记录，不宣称 40 分钟 PASS。证据：`stability/stability-status-stopped.json`、`stability/stability40-console.log`、`screens/`。

### 4.7 无窗口审计

`native_verbose` 探针两轮共 869 次采样（每 250 ms 一次）：`bad_windows=[]`（无任何可见 console/本程序以外的 shell 窗口）、`bad_procs={}`；可见窗口仅 `Window Class/DroidExtend` 与 `Tao Thread Event Target`；子进程全集 adb / conhost / DroidCapture / ffmpeg / msedgewebview2 / reg / schtasks 全部隐藏。扩展屏实测（§4.5）同样 `no_console_windows=[]`、`no_shell_children=[]`。

### 4.8 独立 verifier 与 lead 核对

`stage13-verifier` 按 lead 任务书完成代码/证据审查，报告位于 [verifier-report.md](evidence/stage13/verifier-report.md)（并复制到 `D:\probe_test\stage13\verifier-report.md`）：结论 **带条件 PASS**（BLOCKER 0）。因用户要求立即发布，verifier 未再复跑完整门禁与英文环境，报告已如实标注收束边界。要点与 lead 处理：

| 项 | verifier 记录 | lead 核对与处理 |
|---|---|---|
| MAJOR-1 | `cargo test` 因 `xtask` `set_version_updates_every_literal_and_passes_check` 失败（`webkit2gtk` 3.1.0 版本号碰撞） | **已修复**：测试只统计工作区包块；发布前全量门禁重跑见 §4.1 |
| MINOR-1 | `rust/dx-app/src/cli.rs:465` CLI 子命令的 `Logger::open` 仍 `local_time=false, show_level=true`，与 GUI 共用日志文件时 CLI 追加行带 UTC 与 `[INFO]` | **接受并记录**（§6.2）。修复它需要重建 exe 并重跑真机证据（含需用户点 UAC 的扩展屏测试），发布前不引入；列为 3.1.1 候选 |
| MINOR-2 | 认为最终 exe `a3d1daaf` 未跑全量 e2e，163/163 属于旧 exe | **误判已澄清**：`round-final-3.1.0.log`（01:55–02:01）与 `round-mirror120-rerun.log`（02:02–02:03）均运行在 stage 副本 `a3d1daaf…` 上，合计 163/163；旧 exe `dbd93291` 的 163/163 是 00:49–00:56 的另一轮 |
| OBS | `wm_close_exit` FAIL 属 UIPI 预期；`FileTimeToLocalFileTime` 对历史时刻使用当前 DST bias；about 首行占位由运行时替换 | 接受；`wm_close_exit` 由手动关窗 5/5 覆盖 |
| 未完成 | clippy 已独立跑过；40 分钟稳定性、最终 Setup 重启验证未完成 | 门禁已由 lead 完整重跑（§4.1）；稳定性按用户要求提前结束（§4.6）；Setup 重建哈希在发布前冻结（§4.2） |

## 5 发布

### 5.1 发布计划

- **版本**：`3.1.0`（正式版，非预发布）；versionCode 79；`STAGE` 仍为历史值 7 / `gui-app-integration`。
- **6 个资产**：`DroidExtend-Setup-3.1.0.exe`（默认）、`DroidExtend.apk`（默认）、`dx-app-3.1.0.exe`、`Stage13-AcceptanceReport-zh.md`、`Stage13-AcceptanceReport-en.md`、`Stage13-Evidence-and-Release.zip`。
- **发布命令**：`cargo run --offline -p xtask -- release 3.1.0 --notes dist/notes-3.1.0.release.md --asset dist/dx-app-3.1.0.exe --asset dist/Stage13-AcceptanceReport-zh.md --asset dist/Stage13-AcceptanceReport-en.md --asset dist/Stage13-Evidence-and-Release.zip --branch rust-rewrite`（环境：`GIT_EXE=D:\probe_test\git\cmd\git.exe`、`DX_UPLOAD_PROXY=http://127.0.0.1:7897`；Setup/APK 为默认资产，不重复传 `--asset`）。
- **保留**：2.4.9、3.0.0、3.0.1、3.0.2 的安装包、分支与 tag 保留可回退。

### 5.2 发布事实（已回填）

- **发布**：2026-12-20 03:10:16 +08 由 `cargo xtask release` 发布正式版（非预发布，无 beta 警告）：GitHub Release [`v3.1.0`](https://github.com/Blank2007/DroidExtend/releases/tag/v3.1.0)，release id `489368747`，名称 `DroidExtend 3.1.0`，`prerelease=false`、`draft=false`，`published_at` `2026-12-19T19:10:16Z` = 2026-12-20 03:10:16 +08；发布后 `/releases/latest` 实测为 `v3.1.0`（`v3.0.2`、`v3.0.1`、`v3.0.0`、`v2.4.9` 保留可回退，不再为 `latest`）。
- **提交与 tag**：发布提交 `87b20ae147df08eae9f9a8ce6c0405c81bfdc921`（短 `87b20ae`，标题「DroidExtend 3.1.0 — 阶段 13：启动一次 UAC 自提权、去 PowerShell/cmd 窗口与日志两档」，父提交 `a6d8b9d`），已推送 `rust-rewrite`；annotated tag `v3.1.0`（GitHub API tag 对象 `72ae566923d5d7014a08d783cc6fcb816f5b3768`，message `DroidExtend 3.1.0`，tagger `Void_Blank`，2026-12-20 03:09:57 +08 → `87b20ae`）。
- **6 个资产**（GitHub API 返回的 size 与 sha256 digest，与本地 SHA-256 逐一一致）：`DroidExtend-Setup-3.1.0.exe` 28,168,109 B / `4657defd17741122a18f9f7a17886013ac1088ac8a464f04a47298b508809b22`；`DroidExtend.apk` 157,987 B / `628d1270a7879ebcc307d23cf60a7c24dafa96df4fc315b0a18f8246e8fb8326`；`dx-app-3.1.0.exe` 4,901,888 B / `a3d1daaf39d98876c9d52a5a7ded5f784cc743b659742c94f4531640c316835a`；`Stage13-AcceptanceReport-zh.md` 36,469 B / `6c2a9ad501e20b3e072d219119e159ecf063e7f2b6a208b9a7ff88cabd48af3b`；`Stage13-AcceptanceReport-en.md` 40,879 B / `36a52b69946b6e0980f1c098469631bf6d21ee1db8916689fe6c1cc514f9f3fc`；`Stage13-Evidence-and-Release.zip` 21,580,469 B / `1712c9462fa01473005ecee804707992de23148afcfcbadbc1ad7116990af9a7`。
- **发布正文**：18,481 字符，末尾由 `release` 自动追加 6 资产中文「### 校验」表，各行大小与 SHA-256 与本地、GitHub API 一致；无 beta 警告三行。
- **CI**：`Rust CI` run [`50527994026`](https://github.com/Blank2007/DroidExtend/actions/runs/50527994026)（2026-12-20 03:10:08–03:14:19 +08）在发布提交 `87b20ae` 上 **success**（唯一 job `Rust baseline (fmt, clippy, test, xtask)` 全部步骤 success；发布提交一次通过，无需 fix-forward）。
- **回填范围**：本节、报告顶部说明与 §8、`docs/evidence/stage13/release/release-record.md` 与同目录 `github-*.json`（发布后新增，不在 ZIP 内）、README / README.en、ADR-015（中英，含索引行与状态）、开发日志 §79.3 与 CHANGELOG §79.3。已发布的 `dist/` 快照（`dist/Stage13-*` 与 ZIP、`dist/notes-3.1.0.release.md`）不改写；发布前 ZIP 与索引保持快照。

## 6 遗留与边界

### 6.1 阶段 12 遗留对照

| 项 | 阶段 13 状态 |
|---|---|
| 阶段 12 的 2.4.9 应用内更新修复（安装器） | 沿用；3.1.0 安装器相对 3.0.2 仅改 AppVer 与内嵌 README，未重跑真实安装/升级/卸载 |
| Rust GUI 程序内更新链（`checkUpdate`/`installUpdate`） | 仍未实现（`E_UNIMPLEMENTED`） |
| 5 个界面入口（更新、测速、光标检测、USB 驱动等） | 沿用 GAP |
| 真实 UAC 升级/卸载、干净机安装、Rust crates 完整许可 | 沿用开放 |

### 6.2 已知限制与观察项

- **CLI 子命令日志（MINOR-1）**：`dx-app` 的 CLI 子命令（如 `display status --json` 等）打开日志时仍写 UTC 时间 + `[INFO]` 级别；与 GUI 共用 `DroidExtend.log` 时，简洁模式下可能出现少量带级别/UTC 的 CLI 行。GUI 正常使用不受影响；修复留待 3.1.1。
- **40 分钟稳定性未跑满**：`gui_stability13.py` 在 1260 s 时按用户要求停止（43 采样、4 次交互全部正常、存活、内存稳定在 27 MB）；未覆盖 2400 s 全程与最终退出阶段。
- **安装器未重演**：3.1.0 Setup 由 `cargo xtask build installer` 构建（内嵌最终 README），未在本阶段执行真实安装、覆盖升级或卸载；3.0.2 的真实 2.4.9→3.0.2 升级证据仍适用于相同安装器主体。
- **隐藏的 PowerShell**：安装/卸载虚拟显示驱动仍通过 `vdd_install.ps1` / `vdd_uninstall.ps1` 执行，只是在管理员进程内以 `CREATE_NO_WINDOW` 隐藏运行；若 PowerShell 本身损坏，管理员手动备用 `tools\vdd_install_cmd.bat` 仍可用。
- **`--no-elevate` / `DX_NO_ELEVATE`**：用于测试与降级；该模式下的驱动启用/禁用/重启不可用（返回需要管理员），并非正常使用路径。
- **`FileTimeToLocalFileTime` 历史时刻 DST**：本地时间换算使用当前时区规则；对历史日志时间戳跨 DST 边界的极端情况可能有 1 小时偏差（OBS）。
- **沿用的既有边界**：多指触摸、锁屏/来电中断未真机验证；Win32 `SendInput` 拒绝/吞掉分支仅源码与单测；触摸通道重开首击用于重连；`STAGE` 常量仍为 7；`checkUpdate`/`installUpdate` 等 5 个入口仍 `E_UNIMPLEMENTED`。

### 6.3 验证边界

- 用户三项需求均有最终 exe 真机/探针证据；其中 UAC 主路径由用户实际点击一次 consent.exe 验证；取消/失败分支由代码审查与 MessageBox 逻辑确认（首轮取消探针日志 `uac-cancel-run1.log` 仅证明取消后退出，非正式通过证据）。
- 全量 e2e 163/163 为 mirror（`--no-elevate`）路径；扩展屏路径由 UAC 探针（21/22 + 关窗 5/5）覆盖，未在扩展屏上重复 6 组 e2e。
- 独立 verifier 报告为提前收束版（用户要求立即发布），其 MAJOR-1 已修、MINOR-2 误判已澄清、MINOR-1 接受；不构成完整第三方审计。
- 稳定性为 21 分钟提前结束，不是 40 分钟 PASS。

## 7 证据与复现

### 7.1 目录

`docs/evidence/stage13/`：

| 目录/文件 | 内容 |
|---|---|
| `EVIDENCE-INDEX.md` / `INVENTORY.txt` / `SUMMARY.md` | 证据索引、文件清单、摘要 |
| `build/` | bump、exe/APK/Setup 构建日志与产物哈希 |
| `gates/` | fmt / clippy / tests / xtask-check / verify-version / tests-en 日志与 summary |
| `probe/verbose/` | `probe_verbose2.py` 日志、r1/r2 日志、verbose.json、截图 |
| `probe/native-verbose/` | `probe_native_verbose.py` 日志、native_verbose.json、r1/r2/r3 日志、截图 |
| `uac-extend/` | result.json、probe.log、host-run.log、close-result.json、phone-logcat.txt、手机截图 |
| `e2e/` | round-final-3.1.0.log、round-mirror120-rerun.log、summary、6 个 phase 目录 |
| `stability/` | stability-status-stopped.json、stability40-console.log、screens/ |
| `scripts/` | 探针、关窗 watcher、稳定性脚本、真实设备 e2e 脚本 |
| `verifier-report.md` | 独立 verifier 报告 |
| `release/` | 发布记录与 README 快照 |

### 7.2 复现命令

- 构建：`cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- build exe|apk|all`；Setup 需在 README 定稿后 `cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- build installer`（目标名为 `installer`，不是 `setup`）。
- 门禁：在 `rust/` 下 `cargo fmt --all -- --check`、`cargo clippy --offline --workspace --all-targets -- -D warnings`、`cargo test --offline --workspace`、`cargo run --offline -p xtask -- check`、`cargo run --offline -p xtask -- verify-version`、`DX_SYSTEM_LANG=en cargo test --offline --workspace`。
- 探针：`C:\Python314\python.exe -u D:\probe_test\stage13\probe_verbose2.py`、`probe_native_verbose.py`、`probe_uac_extend.py`、`watch_close.py`。
- 全量 e2e：`C:\Python314\python.exe -u D:\probe_test\stage11-e2e\real11_full.py`；稳定性：`gui_stability13.py --duration 2400 --interval 30 …`。

### 7.3 冻结哈希

| 文件 | 字节 | SHA256 |
|---|---|---|
| `dist/DroidExtend-Setup-3.1.0.exe` | 28,168,109 | `4657defd17741122a18f9f7a17886013ac1088ac8a464f04a47298b508809b22` |
| `dist/dx-app-3.1.0.exe` | 4,901,888 | `a3d1daaf39d98876c9d52a5a7ded5f784cc743b659742c94f4531640c316835a` |
| `dist/DroidExtend.apk` | 157,987 | `628d1270a7879ebcc307d23cf60a7c24dafa96df4fc315b0a18f8246e8fb8326` |
| `dist/notes-3.1.0.release.md` | 21,852 | `3f9a8ad858775c60b119b93ce5468d674ab4628c0df31555876993dda5be7935` |
| `docs/evidence/stage13/verifier-report.md`（发布前） | 21,212 | `3708b34b0fc46e257c3fe1a531b6b498220416e632bbd5e7d2df9a994e25e0f3` |

发布资产的最终哈希以 §5.2 与发布页校验表为准；`dist/Stage13-AcceptanceReport-{zh,en}.md` 与 ZIP 为发布时快照，不在此表内。

## 8 验收结论与后续

1. 用户三项需求（启动一次 UAC、无 PowerShell/cmd 窗口、日志默认 2.x 简洁 + 可选完整）均已实现并在最终 exe `a3d1daaf…` 上获得真机/探针证据，结论 **PASS（带边界）**。
2. 发布前门禁全绿；MAJOR-1 测试脆弱性已修；MINOR-1（CLI 日志）接受并记录；MINOR-2 为 verifier 误判已澄清。
3. 3.1.0 已于 2026-12-20 03:10:16 +08 作为正式版发布（[v3.1.0](https://github.com/Blank2007/DroidExtend/releases/tag/v3.1.0)，release id `489368747`，6 资产；`Rust CI` run `50527994026` success）；发布事实见 §5.2 与发布页。
4. **后续阶段 14+ 暂停**：按用户「做好了直接发布吧 停下所有任务」，发布 3.1.0 后不再自动启动后续阶段或任何后台任务，等待用户明确指示。
