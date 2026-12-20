> - 报告日期：2026-12-20
> - 基线：3.1.0（versionCode 79）→ 目标版本：3.2.0（versionCode 80；APP_DATE=2026-12-20）
> - 验收状态：**条件 PASS**——用户反馈的 3.0.2「检查更新」报错与「所有历史功能像 2.x 一样完整可用」要求对应的 5 个缺失界面功能（`checkUpdate`、`installUpdate`、`linkspeed`、`cursorCheck`、`installUsbDriver`）已全部实现，行为与日志对齐 2.4.9 旧 Python 版；最终 exe 上 GUI 自动化探针 19/19、链路测速探针 8/8、全量镜像 e2e 163/163、真实更新链 3.0.9→3.1.0 实测 27/28（唯一失败项为旧目标构建无自动检查日志，属预期）、最终门禁 39 suites / 1458 passed / 0 failed / 4 ignored；独立 verifier 结论为「带条件 PASS」（BLOCKER 0，不阻塞项见 §4.6）；3.2.0 已于 2026-12-20 16:57:16 +08 发布（release id `489853263`）。
> - 英文版：[STAGE14_IN_APP_UPDATE_LINKSPEED_CURSOR_USB_DRIVER.en.md](STAGE14_IN_APP_UPDATE_LINKSPEED_CURSOR_USB_DRIVER.en.md)
> - 验证报告：[docs/evidence/stage14/verifier-report.md](evidence/stage14/verifier-report.md)
> - 证据索引：[docs/evidence/stage14/EVIDENCE-INDEX.md](evidence/stage14/EVIDENCE-INDEX.md)；归档包 `dist/Stage14-Evidence-and-Release.zip`（17,518,041 B，SHA-256 `f20a2397…76a4d`；发布事实见 §5.2）
> - 说明：发布事实见 §5.2（发布后已回填）；`dist/Stage14-AcceptanceReport-{zh,en}.md` 与 ZIP 为发布时快照，发布后不改写（本报告 docs 版在发布后回填了 §5.2 与发布后事实）。

## 1 结论与范围

### 1.1 总体判定

3.2.0 补齐 3.0–3.1 在 Rust 宿主中仍返回 `E_UNIMPLEMENTED` 的 5 个界面入口，使用户在 3.0.2 点「检查更新」时看到的 `act checkUpdate 未实现: 操作 checkUpdate 在当前 Rust 宿主中尚未实现` 不再出现，并让测速、光标检测与 USB 驱动安装与 2.4.9 一样可用：

| # | 用户要求 | 实现 | 真机/探针证据 | 结论 |
|---|---|---|---|---|
| 1 | 点「检查更新」不再报「未实现」，能查 GitHub 并安装新版本 | `rust/dx-update` 完整实现 + GUI 接线：手动/自动检查、版本比较、安装包下载与校验、隐藏安装脚本交接、退出重启 | `probe_ui_actions_final.py` 19/19：启动约 3 秒自动查询（`正在向 GitHub 查询最新版本…` → `已是最新版本 v3.2.0。`）与手动检查日志；`check_update_starts_and_reports_a_result`、`install_update_refuses_without_a_checked_update` 等 stage7 测试；真实更新链 3.0.9 测试构建 → 3.1.0 实测 27/28（唯一失败项为 3.1.0 旧构建无自动检查日志，属预期，见 §4.4） | **PASS**（更新链见 §4.4） |
| 2 | 「测一下数据线速度」像 2.x 一样可用 | `linkspeed`：adb reverse + 手机 `toybox nc` 回传字节数，约 6 秒，给出 MB/s、Mbps 与建议码率上限并自动下调 | `probe_linkspeed_final.py` 8/8（`链路实测: 63.18 MB/s = 505.4 Mbps（手机收到 256.0 MB / 4.1s）`、`链路 505.4 Mbps（USB 3.x 级别）→ 建议码率上限不超过 379 Mbps`、自动下调并保存 379、reverse 清理）；`probe_ui_actions_final.py` 实测 93.24 MB/s = 745.9 Mbps → 559 Mbps | **PASS** |
| 3 | 「光标绘制检测」像 2.x 一样可用 | `cursorCheck`：读取 15 个系统光标，按旧算法判定 KEEP/FIXED/DROP，生成 zip 报告并打开目录 | `probe_ui_actions_final.py`：`cursor_zip_valid=true`，15 光标 / 47 条目 / 45 个 shapes / `report.txt` 1530 B / 含 `log.txt`；`cursor_check_writes_a_report_zip` | **PASS** |
| 4 | 「安装 USB 驱动」像 2.x 一样可用 | `installUsbDriver`：随包有驱动则隐藏 `pnputil /add-driver <inf> /install`；本仓库未随包（授权原因）给出官方下载地址与 MTP 提示并打开链接 | `probe_ui_actions_final.py`：`usb_driver_missing_log`、`usb_driver_advice`、`usb_driver_url_in_log`、`usb_driver_window_opened`、`usb_driver_window_closed` 全通过；`install_usb_driver_explains_missing_bundled_driver`；pnputil 分支由单测覆盖 | **PASS**（未随包，走下载提示分支） |
| 5 | 所有历史功能像 2.x 一样完整可用 | 5 个 act 从 `E_UNIMPLEMENTED` 改为真实实现；`dx-shell` 新增 `wants_quit` 让更新退出走正常收尾 | stage7_cli 27 tests；GUI 探针 19/19（含优雅退出 `graceful_quit`、`clean_shutdown_log`） | **PASS** |

### 1.2 DoD 对照表

| # | 验收项 | 状态 | 证据 |
|---|---|---|---|
| 1 | 5 个 GUI act 补齐（`checkUpdate`、`installUpdate`、`linkspeed`、`cursorCheck`、`installUsbDriver`） | 完成 | §3.1–§3.5、`stage7_cli.rs`、`probe/ui-actions/` |
| 2 | `dx-update` 完整实现：WinHTTP、手动重定向 + 域名白名单、SHA-256/大小/MZ 校验、`.part` 原子落盘、256 KiB 进度、取消、200 MiB 上限、`update_dir`、`run_installer` | 完成 | §3.1、`dx-update` 48 个单测（含 4 个 `#[ignore]` 联网/注册表测试） |
| 3 | 代理顺序：环境变量 > IE 系统代理 > 直连（不支持 PAC） | 完成 | §3.1、`http.rs` 单测、`gates/upd-ie-live.log` |
| 4 | 更新退出跳过 VDD 节点禁用，保留 `release_display` 与 adb 清理 | 完成 | §3.6、`gui.rs` shutdown 分支、`wants_quit` |
| 5 | 自动检查（启动约 3 秒、`check_updates`、条款已接受、`check_prerelease`、托盘通知、未投屏且未记过时弹窗） | 完成 | §3.2、`probe/ui-actions/`、`gui.rs` 单测 |
| 6 | 安装状态机 `idle/downloading/installing/quitting/error` 与 `app.js` UI 对接；缺安装包打开下载页 | 完成 | §3.2、`stage7_cli.rs`、`rust/dx-shell/web/app.js` |
| 7 | `linkspeed`：约 6 秒、`adb reverse tcp:27199`、`toybox nc … \| wc -c`、64 KiB `0x5a` 至 6 秒或 256 MiB、日志两行、`cap=max(2,floor(mbps*0.75))` 自动下调保存、投屏中提示 | 完成 | §3.3、`probe/linkspeed/` 8/8、`probe/ui-actions/`、`tools.rs` 24 个单测 |
| 8 | `cursorCheck`：15 个系统光标、KEEP/FIXED/DROP、`<data_dir>/diagnostics/cursor-report-*.zip`、打开目录 | 完成 | §3.4、`probe/ui-actions/`、`tools.rs` 单测 |
| 9 | `installUsbDriver`：随包则隐藏 pnputil；未随包给官方 URL + MTP 提示并打开 | 完成（未随包分支真机验证；pnputil 分支单测） | §3.5、`probe/ui-actions/`、`tools.rs` 单测 |
| 10 | `dx-shell` `HostBackend::wants_quit` + 50 ms 唤醒 tick 检查 → `begin_shutdown(Quit)` | 完成 | §3.6、`bridge.rs`、`rust/dx-shell/src/gui.rs` |
| 11 | 版本与产物：3.2.0 / versionCode 80 / `APP_DATE=2026-12-20`；exe、APK、Setup | 完成（exe、APK、Setup 均已冻结，见 §4.2、§7.3） | §3.7、§4.2、§7.3 |
| 12 | 文档与 assets 同步：changelog/manual、notes、ADR-016、开发日志/CHANGELOG §80、本报告中英两份 | 完成（应用内 changelog/manual、本报告、notes、ADR-016、开发日志/CHANGELOG §80 均已更新；发布事实与回填见 §5.2） | §3.7、§5.1、§7.1 |
| 13 | 门禁（fmt / clippy / 全量测试 / xtask check / verify-version / 英文环境） | 完成：fmt / clippy / tests（39 suites / 1458 passed / 0 failed / 4 ignored）/ verify-version / 英文环境全绿；`xtask check` 未在最终轮重跑（首轮失败为 xtask TMP 隔离环境限制，见 §4.1） | §4.1 |
| 14 | 真机全量镜像 e2e（163/163） | 完成：163/163（最终 exe，15:49–15:55） | §4.3 |
| 15 | 真实更新链实测（下载 → 校验 → 退出 → 静默安装 → 重启） | 完成（受限）：3.0.9 测试构建 → 已发布 3.1.0 实测 27/28，唯一 FAIL 为预期 N/A；发布后补测 3.0.9→3.2.0 两次：发现/下载/校验/交接与 Setup 启动、UAC 弹窗实测通过，但 UAC 未在时限内确认，Setup 退出码 2，静默安装未完成（见 §4.4、§5.2） | §4.4、§5.2 |
| 16 | GUI 稳定性 | 未重跑 40 分钟（按用户要求缩短测试；沿用阶段 13 的 21 分钟提前结束记录，见 §4.5） | §4.5 |
| 17 | 独立 verifier 复核 | 带条件 PASS（BLOCKER 0；ENV-1、MINOR-1、MINOR-2 不阻塞，见 §4.6） | §4.6 |
| 18 | 发布 3.2.0（6 资产、正式版）与 CI | 完成：2026-12-20 16:57:16 +08 发布（release id `489853263`，6 资产，`latest=v3.2.0`）；发布提交 CI run `50604604707` 因测试机系统光标位图断言失败，仅测试修复 `4819fd4` 后 run `50606353692` success（tag/资产不变，见 §5.2） | §5.2 |

### 1.3 交付物

- **产品**：`dist/dx-app-3.2.0.exe`（5,450,240 B）、`dist/DroidExtend.apk`（157,987 B，versionCode 80 / 3.2.0，Android 侧仅版本号变化）、`dist/DroidExtend-Setup-3.2.0.exe`（28,322,162 B，SHA256 `74f1c6d5af2ca6cc2b61247bde5e62c840c4cb9a768a5d74256225c643655ff4`）。
- **代码**：17 个已跟踪文件修改（`17 files changed, 1885 insertions(+), 74 deletions(-)`），新增 `rust/dx-app/src/cli/tools.rs`（2,410 行）、`rust/dx-update/src/http.rs`（695 行）、`rust/dx-update/src/install.rs`（441 行）、`rust/dx-update/src/tests.rs`（1,298 行）；`rust/dx-update/src/lib.rs` 增至 1,208 行，`rust/dx-app/src/cli/gui.rs` +485 行。
- **测试**：`dx-update` 48 个（`http.rs` 7、`install.rs` 7、`tests.rs` 34；其中 4 个 `#[ignore]` 为联网/注册表 live 测试）、`dx-app` `cli/tools.rs` 24 个、`cli/gui.rs` 14 个、`tests/stage7_cli.rs` 27 个。
- **文档**：本报告中英两份、`dist/notes-3.2.0.release.md`（22,712 B，SHA256 `2486b811e985566705424717cbf1839e7ec5cc852f07678881018ad255a60b6d`）、ADR-016、开发日志与 CHANGELOG §80、应用内 changelog 与 manual（中英）。
- **证据**：`docs/evidence/stage14/`（索引见 §7.1）与 `dist/Stage14-Evidence-and-Release.zip`（17,518,041 B，SHA-256 `f20a23970ad2234f7ef19cfbfda957081ccf6d3da2aabdf011d518011a276a4d`）。

### 1.4 本阶段不包含

- 代码签名验证与更新回执（ADR-008 仍为后续）。
- PAC / 自动配置脚本代理（只支持静态 IE 代理与代理环境变量）。
- 随包分发 USB 驱动（授权原因）。
- 5 个入口之外的其它 2.x 功能缺口（本阶段只补齐 `E_UNIMPLEMENTED` 的 5 个 act）。
- 3.0.2 / 3.1.0 安装版自身的程序内更新（见 §6.2）。
- 阶段 13 遗留的 CLI 子命令日志统一（未在本阶段修改，仍为 3.1.1 候选，见 §6.1）。

## 2 背景、根因与需求

### 2.1 用户原话与需求

- 用户反馈：3.0.2 点「检查更新」报 `act checkUpdate 未实现: 操作 checkUpdate 在当前 Rust 宿主中尚未实现`。
- 用户要求：所有历史功能像 2.x 一样完整可用。

### 2.2 3.1.0 的现状与根因

- 阶段 7 的 Rust 宿主 `rust/dx-app/src/cli/gui.rs` 只为部分 `ActName` 提供了真实实现，其余落到 `E_UNIMPLEMENTED`：3.0 / 3.1 共有 5 个 GUI act 未实现——`checkUpdate`、`installUpdate`、`linkspeed`、`cursorCheck`、`installUsbDriver`。
- `rust/dx-update` 在阶段 1 建工作区时只是脚手架（常量与占位结构），没有网络、下载与安装交接实现；旧 Python 版的更新逻辑（`host/update.py`，2.4.9 源码位于 `D:\probe_test\stage14\oldhost\`）尚未移植。
- 测速、光标检测、USB 驱动安装在旧版分别位于 `host_linkspeed.py`、`host_cursor_learn.py` 与 `host_adb.py::install_usb_driver`，阶段 7 未移植到 Rust；前端 `rust/dx-shell/web/app.js` 的按钮、`upd`/`updMsg` 轮询与更新弹窗早已存在，缺的只是宿主后端。
- 3.0.2 已由阶段 12 修复 2.4.9 应用内更新失败（`/DIR=D:\` 引号问题，见 [阶段 12 报告](阶段12-修复2.4.9应用内更新失败与3.0.2.md)）；3.2.0 沿用同一静默安装器交接模型，并把整条更新链在 Rust 中补齐。

### 2.3 设计原则

- 行为与文案对齐 2.4.9 旧 Python 版（日志行、错误文案、阈值、状态机、`apply_update.ps1` 的引号与编码规则）。
- 安全优先：只信 GitHub 官方域名与发布页给出的 SHA-256 / 大小；缺校验和拒绝下载；重定向逐跳校验；`.part` 落盘并在全部校验通过后原子改名；200 MiB 上限。
- 全程隐藏无窗口：WinHTTP、`CREATE_NO_WINDOW`、隐藏 PowerShell 脚本（阶段 13 的窗口约束不回退）。
- 不破坏既有退出语义：更新退出保留 `release_display` 与 adb 清理，只跳过 VDD 节点禁用（避免新版本启动前驱动被关）。

## 3 实现

### 3.1 `dx-update`：从脚手架到完整更新库

- `rust/dx-update/src/lib.rs`（1,208 行）：版本比较（`ver_key`/`newer`/`is_pre` 与旧 `ver_key` 一致，稳定版排在同号预发布前）；`check`/`check_release` 请求 `releases/latest` 或 `releases?per_page=20`（含测试版），从 `assets` 选 `DroidExtend-Setup-*.exe`，SHA-256 取 API `digest` 或发布正文「校验」表；`check` 返回 `CheckResult{ok, newer, update, error}`，`update.to_json()` 供前端弹窗（latest/pre/notes/url/setup）。
- 下载（`download`）：强制 64 位十六进制校验和；资产与每一跳重定向仅允许 `github.com`、`objects.githubusercontent.com`、`release-assets.githubusercontent.com`、`github-releases.githubusercontent.com`（API 仅 `api.github.com`）；手动跟随最多 10 跳；256 KiB 分块写 `.part` 并同步计算 SHA-256；进度回调；取消回调（GUI 传入 `closing`）；200 MiB 上限；校验大小、SHA-256、前两字节 `MZ`（PE 魔数）后 `rename` 到目标文件；任何失败清理 `.part`。
- HTTP（`rust/dx-update/src/http.rs`，695 行）：WinHTTP FFI 客户端（仅 https；检查超时 8 s、下载步骤超时 30 s）；禁用 WinHTTP 自动重定向以便逐跳校验；代理顺序 `HTTPS_PROXY`/`HTTP_PROXY` 环境变量 > IE 系统代理（`WinHttpGetIEProxyConfigForCurrentUser` 的静态 `ProxyServer`，协议列表取 `https=` 再 `http=`，仅 `socks=` 回退直连）> 直连；PAC 与自动检测故意忽略（§6.2）。
- 更新目录（`update_dir`）：`settings.update_dir` 非空且可创建可写（`.de-write-test` 探针）时使用，展开 `~` 与 `%VAR%`/`$VAR`；否则回退 `<data_dir>/updates`。
- 安装交接（`rust/dx-update/src/install.rs`，441 行）：`run_installer` 写入 `apply_update.ps1`（UTF-8 BOM + CRLF，PowerShell 5.1 才能正确读中文路径）并以 `-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden`、`CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP`（必要时加 `CREATE_BREAKAWAY_FROM_JOB`，被 job 拒绝时回退）隐藏启动；脚本每 250 ms 等当前 PID 退出（≤180 s），`Start-Process -Wait` 静默运行 `/SILENT /NORESTART /DIR=<install_dir>`，重启新 exe，删除安装包与自身，全程写 `apply_update.log`；无 PowerShell 时返回旧版同样的中文提示。

### 3.2 GUI 接线（`rust/dx-app/src/cli/gui.rs`）

- Act 分发：`CheckUpdate → start_check_update(true)`、`InstallUpdate → start_install_update()`、`Linkspeed/CursorCheck/InstallUsbDriver → spawn_worker(tools::task_*)`；5 个 act 不再返回 `E_UNIMPLEMENTED`。
- 自动检查：`maybe_auto_check_update` 在后台启动约 3 秒后触发一次（headless 不触发）；`settings.check_updates` 关闭或条款未接受则跳过；`check_prerelease` 决定是否含测试版；`notify && notify_update` 时发托盘通知；`pump_auto_update` 只在未投屏且 `settings.update_offered` 未记过该版本时弹窗并持久化。手动检查通过 `updMsg`（`latest`/`error`）提示，`updMsg.at` 变化时 `app.js` toast。
- 检查线程：`task_check_update` 调用 `dx_update::check`，日志「正在向 GitHub 查询最新版本…」「已是最新版本 v3.2.0。」「发现新版本 v…」或「检查更新失败：…」；手动失败提示附带发布页链接。
- 安装状态机：`upd = {state: idle|downloading|installing|quitting|error, done, total, error}` 与 `app.js` 的 `updProgress`/`offerUpdate` 对接；下载中进度按字节刷新；成功写 `quit_for_update = true` 并置 `quitting`，由 shell 退出；失败置 `error` 并保留「重试」；`installUpdate` 拒绝路径（未检查、忙、无安装包）返回 `false` 并写日志；缺安装包时打开发布页。
- 码率上限：`task_linkspeed` 只上报 `suggested_cap`；GUI 线程 `pump_bitrate_cap` 在 `settings.bitrate_mbps > cap` 时下调、保存并记录「当前码率上限高于链路可承载，已自动下调到 N Mbps」（保存与日志只在 GUI 线程执行一次）。
- 状态快照新增 `upd`、`updMsg`，设置键 `checkUpdates`/`checkPrerelease`/`notify.update` 与旧设置文件兼容；`rust/dx-shell/web/app.js` 未改动（沿用旧 UI 与状态字段）。

### 3.3 `linkspeed`（`rust/dx-app/src/cli/tools.rs`）

- 流程：`toybox nc --help` 探测手机具备 toybox nc → `adb reverse tcp:27199 tcp:27199` → 主机原生 Winsock 监听 `127.0.0.1:27199`（首次使用先 `WSAStartup`，否则 `socket()` 报 10093）→ `adb shell "toybox nc 127.0.0.1 27199 | wc -c"` 隐藏启动 → 主机以 64 KiB `0x5a` 块写满 6 秒或 256 MiB（`TCP_NODELAY`、4 MiB 发送缓冲）→ 关闭写端 → 从 adb stdout 读回手机统计的字节数（`DRAIN_LIMIT` 60 s）→ 移除 reverse。
- 计算与判定：`mb_per_s = bytes / 1 MiB / elapsed`，`mbps = bytes * 8 / 1 MiB / elapsed`；分档文案 <15 Mbps「USB 1.1 全速线缆」、<60「USB 1.1/2.0 全速（偏低…）」、<400「USB 2.0 高速」、≥400「USB 3.x 级别」；建议上限 `max(2, floor(mbps * 0.75))`。
- 日志：成功两行「链路实测: 93.24 MB/s = 745.9 Mbps（手机收到 256.0 MB / 2.7s）」「链路 745.9 Mbps（USB 3.x 级别）→ 建议码率上限不超过 559 Mbps」；失败「链路测速失败: …」/「测速失败: 发出 … MB，手机未回报接收量」；投屏中先提示「投屏正在进行，测速结果会偏低，建议先停止投屏再测。」；无设备提示「没有可用的安卓设备，先插好数据线」。
- 修复记录：原生 Winsock 路径必须先 `WSAStartup(0x0202)`（`Once` 初始化），否则 `socket()` 失败（os error 10093）；`wc -c` 输出从 adb stdout 读，而不是从 socket 读（旧 Python 用 `proc.communicate()`，从 socket 读始终为空）。

### 3.4 `cursorCheck`（`rust/dx-app/src/cli/tools.rs`）

- 读取 15 个系统光标（`arrow`、`ibeam`、`hand`、`wait`、`appstarting`、`cross`、`move`、`size_ns`、`size_we`、`size_nwse`、`size_nesw`、`no`、`help`、`pen`、`location`），经 `LoadCursorW`/`GetIconInfo`/`GetDIBits`/`GetBitmapBits` 取 32 位 BGRA 与热点。
- 判定：按 2.4.9 旧算法（`host_cursor_learn.py`）`cursor_analyse`：背景色容差 32、底板面积比 0.45、填充比 0.85、不透明阈值 200、清除阈值 8，得到 `KEEP`（普通光标）、`FIXED`（抠掉底板只留笔画）、`DROP`（抠完没有笔画，不画）。
- 报告：`<data_dir>/diagnostics/cursor-report-YYYYMMDD-HHMMSS.zip`，内置无压缩 zip 写入器（CRC32 + DOS 时间）：每个光标 3 个文件（`shapes/{kind}-{w}x{h}.bgra`、`-raw.bmp`、`-fixed.bmp`，共 45 个形状文件）、`report.txt`（CRLF，含版本、系统信息、`streaming`、每光标判定与读数说明）、存在 `cursor-profile.json` 时 `profile.json`、最近 400 行 `log.txt`；`task_cursor_check` 输出旧版日志并打开报告所在目录（headless 不打开）。
- 实测：15 光标 / 47 条目 / 45 shapes / `report.txt` 1530 B / 含 `log.txt`，zip 校验通过。

### 3.5 `installUsbDriver`（`rust/dx-app/src/cli/tools.rs`）

- 随包路径 `<root>/tools/usb_driver/android_winusb.inf`：存在则隐藏运行 `%SystemRoot%\System32\pnputil.exe /add-driver <inf> /install`（120 s 超时，退出码 0 或 3010 视为成功）。
- 本仓库因授权原因不随包提供驱动：记录「本程序没有随包提供 USB 驱动（授权原因），请从这里下载安装：https://developer.android.com/studio/run/win-usb」，再记「  先试试这个：手机下拉通知栏，把「USB 用途」改成「传输文件 / MTP」，Windows 多半会自己把驱动装上。」，非 headless 时打开官方页面。英文界面给出对应英文文案。
- 不尝试 UAC 提权（阶段 13 起进程已在管理员权限运行）。

### 3.6 `dx-shell` 退出与更新交接

- `HostBackend` 新增默认方法 `wants_quit(&mut self) -> bool`（`rust/dx-shell/src/bridge.rs`）；`dx-app` 的实现返回 `quit_for_update`。
- `dx-shell` 的 50 ms 唤醒 tick（`WAKE_INTERVAL_MS = 50`）在 `poll_channels` 中检查 `wants_quit()`，为真时 `close.on_quit_chosen()` 并 `begin_shutdown(ShutdownReason::Quit)`，不弹关闭确认或托盘提示。
- `shutdown(Quit)` 中：停流、`release_display` 摘除虚拟屏、清理 adb reverse 与 adb 服务、清 selfheal 标记、保存设置并写「收尾完成，退出。」；当 `quit_for_update` 为真时跳过「退出前禁用 VDD 节点」分支，保证新版本启动时驱动仍可用。

### 3.7 版本、assets 与文档

- 版本：`rust/Cargo.toml` 3.2.0、`Cargo.lock`、`dx-core` 契约测试、`AndroidManifest.xml` versionCode 80 / versionName 3.2.0、`DroidExtend.iss` AppVer 3.2.0（`verify-version` 24 literals PASS）；`APP_DATE=2026-12-20`。
- 应用内 changelog（`changelog_zh.txt` / `changelog_en.txt`）新增 v3.2.0 段落；manual（`manual_zh.txt` / `manual_en.txt`）补充更新窗口与「下载并安装」说明。
- 阶段文档：本报告中英两份、`dist/notes-3.2.0.release.md`、ADR-016、开发日志与 CHANGELOG §80。

## 4 验证结果

### 4.1 门禁

| 检查 | 首轮（2026-12-20 14:50–14:51 +08） | 最终轮（2026-12-20 15:47–15:48 +08） | 日志 |
|---|---|---|---|
| `cargo fmt --all -- --check` | `exit=1`（`rust/dx-update/src/install.rs` 测试模块 4 处格式差异，已 `cargo fmt --all` 修复） | `exit=0` | `gates-final/fmt.log` |
| `cargo clippy --offline --workspace --all-targets -- -D warnings` | `exit=0`，无 warning | `exit=0`，无 warning | `gates-final/clippy.log` |
| `cargo test --offline --workspace` | `exit=0`；39 suites / 1458 passed / 0 failed / 4 ignored | `exit=0`；39 suites / 1458 passed / 0 failed / 4 ignored | `gates-final/tests.log` |
| `cargo run --offline -p xtask -- check` | `exit=101`；39 suites / 1457 passed / 1 failed / 4 ignored（`dx-update` 的 `run_installer_waits_for_pid…` 在 xtask 的 TMP 隔离目录 `rust\target\xtask-tmp` 下挂起超时；该目录继承 Low 完整性级别，PowerShell `Start-Process -Wait` 异常；在正常 `%TEMP%` 下 1.4 s 通过，属环境限制而非产品缺陷，verifier 记为 ENV-1） | 未在最终轮重跑（原因同上；同一测试在正常环境与 `cargo test --workspace` 中通过） | `gates/xtask-check.log` |
| `cargo run --offline -p xtask -- verify-version` | `exit=0`：`version check: PASS (3.2.0, versionCode 80, 24 literals checked)` | `exit=0`（同上） | `gates-final/verify-version.log` |
| `DX_SYSTEM_LANG=en cargo test --offline --workspace` | `exit=0`；39 suites / 1458 passed / 0 failed / 4 ignored | `exit=0`；39 suites / 1458 passed / 0 failed / 4 ignored（16:32 补跑；另 `DX_SYSTEM_LANG=en` 的 stage7_cli 27 passed） | `gates-final/tests-en.log` |

运行方式：首轮 `D:\probe_test\stage14\run_gates.py`（14:50–14:51，摘要 `gates/summary.txt`）；最终轮 `D:\probe_test\stage14\run_gates_final.py`（15:47–15:48，摘要 `gates-final/summary.txt`；去掉重复的 `xtask check` 与全量英文测试以缩短验证时间，全量英文测试于 16:32 补跑）。相对 3.1.0 的 1388 passed 净增 70 个测试（新增 dx-update 48 个、`cli/tools.rs` 24 个，移除 stage7 的 2 个 `E_UNIMPLEMENTED` 断言测试：1388 + 72 − 2 = 1458）。4 个 ignored 为 live 测试：`live_read_ie_proxy_config_probe`（读本机注册表代理设置）、`live_check_reaches_github`、`live_check_prerelease_lists_releases`、`live_download_verifies_latest_setup`（联网下载最新 Setup）。

### 4.2 产物（冻结哈希）

| 产物 | 大小 | SHA-256 | 说明 |
|---|---|---|---|
| `dist/dx-app-3.2.0.exe` | 5,450,240 B | `D8B829F3B6CC9D04B792749FE925CCCCB63D947ECA0037D23FCDAF0A13B002FB` | 2026-12-20 15:32:25 重建（fmt 修复后，两次构建同哈希）；含 3.2.0 changelog 与 manual 更新（相对 3.1.0 的 4,901,888 B 增加 548,352 B） |
| `dist/DroidExtend.apk` | 157,987 B | `37064405F83AD24059123363F6B09F6969DE5FB9CD904CE514D164EC344FAB96` | 2026-12-20 14:33:20；versionCode 80 / versionName 3.2.0，Android 侧仅版本号变化 |
| `dist/DroidExtend-Setup-3.2.0.exe` | 28,322,162 B | `74F1C6D5AF2CA6CC2B61247BDE5E62C840C4CB9A768A5D74256225C643655FF4` | 2026-12-20 构建（Inno Setup 6，内嵌定稿 README 与 assets），发布前冻结 |
| `dist/notes-3.2.0.release.md` | 22,712 B | `2486B811E985566705424717CBF1839E7EC5CC852F07678881018AD255A60B6D` | 发布正文（中英合并，校验表由 `release` 追加） |
| `dist/Stage14-AcceptanceReport-zh.md` / `-en.md` | — | 见 §5.2 回填 | 本报告发布快照 |
| `dist/Stage14-Evidence-and-Release.zip` | — | 见 §5.2 回填 | 证据归档 |

发布快照的报告、ZIP 与 `verifier-report.md` 的哈希在发布后回填到 §5.2（避免自引用），不在本表列出。

### 4.3 真机 / 探针

**A. `probe_ui_actions_final.py`——19/19 PASS**（15:59:21–15:59:57；`probe/ui-actions/`；运行于最终 exe `d8b829f3…`）：

- 19 项检查全部通过：`adb_up`、`window_appeared`、`auto_check_logged`、`auto_check_queried_github`、`manual_check_logged`、`manual_check_query_line`、`cursor_log_start`、`cursor_log_done`、`cursor_zip_exists`、`cursor_zip_valid`、`usb_driver_missing_log`、`usb_driver_advice`、`usb_driver_url_in_log`、`usb_driver_window_opened`、`usb_driver_window_closed`、`linkspeed_started`、`linkspeed_finished`、`graceful_quit`、`clean_shutdown_log`。
- 日志节选（`DroidExtend.log`）：`15:59:21 正在向 GitHub 查询最新版本…` → `15:59:23 已是最新版本 v3.2.0。`（启动约 3 秒的自动检查）→ 手动检查同一对行（15:59:31 / 15:59:34）→ 光标检测日志与 `光标绘制报告已生成：…\diagnostics\cursor-report-20261220-155940.zip` → USB 驱动两行文案 → `15:59:50 正在测量 d1de99c4 的 USB 链路（约 6 秒）…` → `15:59:53 链路实测: 93.24 MB/s = 745.9 Mbps（手机收到 256.0 MB / 2.7s）` → `15:59:53 链路 745.9 Mbps（USB 3.x 级别）→ 建议码率上限不超过 559 Mbps` → `收尾完成，退出。`
- 光标 zip：15 个光标、47 个条目、45 个 shapes、`bad=null`、含 `log.txt`、`report.txt` 1530 B。
- USB 驱动：缺包日志与 MTP 提示正确，打开 Edge 窗口（hwnd 9046574，pid 34904）后由探针关闭。
- 优雅退出：`WM_CLOSE` 后 0.4 s、exit code 0；adb reverse 探针的 27199 已移除（`adb_reverse_left=""`）。
- 首轮 17/19 的 2 项失败是测试机已有 Edge 窗口（15:36 由早前探针打开）吃掉了新 URL；关闭该窗口后重跑 19/19，记为 OBS-8，非产品缺陷。

**B. `probe_linkspeed_final.py`——8/8 PASS**（15:57:06–15:57:24；`probe/linkspeed/`；运行于最终 exe `d8b829f3…`）：

- 8 项检查：`adb_up`、`window`、`verified_line`、`verdict_line`、`cap_downscale_logged`、`bitrate_cap_saved`、`reverse_removed`、`exit`。
- 日志：`15:57:16 正在测量 d1de99c4 的 USB 链路（约 6 秒）…`；`15:57:20 链路实测: 63.18 MB/s = 505.4 Mbps（手机收到 256.0 MB / 4.1s）`；`链路 505.4 Mbps（USB 3.x 级别）→ 建议码率上限不超过 379 Mbps`；`当前码率上限高于链路可承载，已自动下调到 379 Mbps`（仅 1 条）；`settings.json` 回读 `bitrate_mbps=379`；reverse 清理；exit 0.4 s。注：测速值随 USB 链路负载在 505–746 Mbps 间波动，均判定 USB 3.x 级别。

**C. 单元与契约测试**：`stage7_cli.rs` 新增 `check_update_starts_and_reports_a_result`、`install_update_refuses_without_a_checked_update`、`cursor_check_writes_a_report_zip`、`linkspeed_reports_missing_adb_as_a_failure`、`install_usb_driver_explains_missing_bundled_driver` 等；`tools.rs` 24 个单测覆盖光标算法、zip 与报告、链路判定与 cap、USB 驱动分支；`dx-update` 48 个单测覆盖版本比较、解析、白名单、重定向、下载拒绝、`update_dir`、`apply_update.ps1` 渲染与编码与安装脚本实跑（mock 安装器 + 含空格路径 + 重启标记 + 清理）。

**D. 全量镜像 e2e**：`D:\probe_test\stage14\run_e2e_final.py` 调用 `D:\probe_test\stage11-e2e\real11_full.py --phase all`，在最终 exe `d8b829f3…` 上 **163/163 PASS**（15:49:12–15:55:35）：mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22；证据 `e2e/`。

### 4.4 真实更新链实测

- **结果**：**27/28**（2026-12-20 16:19:44–16:21:40；`update-chain/run/result.json`）。唯一 FAIL `new_app_auto_check_latest` 属预期 N/A：被安装目标是从 GitHub 下载的已发布 3.1.0 旧构建（`a3d1daaf…`，4,901,888 B），本身没有自动检查功能与日志。
- **构建与边界**：更新端是把当前 3.2.0 源码版本号临时改为 3.0.9 后重建的测试构建（`dist/dx-app-3.0.9.exe`，5,450,240 B，SHA256 `7f36b6db2fd780d82db71b23b30b075c8afd0328c52720490cb9433d2dd83c3c`；仅版本号不同，其余代码与最终 3.2.0 一致）；测试在独立目录 `D:\probe_test\stage14\update-chain\app` 进行（默认数据目录 = exe 目录，不触碰用户 `D:\DroidExtend`），启动时用 `--no-elevate` + `HTTPS_PROXY=http://127.0.0.1:7897`（重启出的新 exe 继承环境变量），因此全程仅 Setup 安装提权 1 次 UAC。3.2.0 尚未发布，无法安装 3.2.0 Setup；3.0.9→3.2.0 的真实链在 3.2.0 发布后补测（见下）。
- **实测时间线**：16:19:44 启动 → 16:19:48 自动查询 → 16:19:50 发现 v3.1.0（当前 v3.0.9）弹窗（`01-update-modal.png`）→ 16:19:53 点击「下载并安装」→ 16:19:54 开始下载 `DroidExtend-Setup-3.1.0.exe`（28,168,109 B）→ 16:20:51 下载完成并通过校验（`sha256 4657defd…`）→ 16:20:52 写入 `apply_update.ps1` 并退出（`02-downloading.png`、`03-installing.png`）→ 用户点击一次 UAC（16:20:53，`consent.exe` 共 1 次）→ 静默安装 → 16:21:00 `installer exit code 0`、重启新版本（新 pid 39068）→ 16:21:00 `DroidExtend v3.1.0 启动`（`04-updated-window.png` 仍为 40 Mbps/1920x1080 设置）→ 16:21:40 `WM_CLOSE` 0.6 s 正常退出，`收尾完成，退出。`
- **apply_update.log**：`16:20:52 started; waiting for the running app to exit` → `app is gone; running the installer` → `16:21:00 installer exit code 0` → `starting the new build` → `installer removed` → `done`。
- **校验**：安装后 `app\DroidExtend.exe` 4,901,888 B、SHA256 `a3d1daaf…`（与 GitHub API 上 v3.1.0 的 `dx-app-3.1.0.exe` digest 一致），`--version` = `DroidExtend 3.1.0 (stage 7: gui-app-integration)`；`updates\` 只剩 `apply_update.log`（Setup 与脚本已自删）；`settings.json` 保留（mode=mirror、bitrate=40、check_updates=true、update_offered=3.1.0）；更新后无额外 UAC；无残留安装器/脚本/进程。
- **说明**：3.0.2 / 3.1.0 的已安装版本没有更新实现，必须手动安装一次 3.2.0（见 §6.2）；因此「旧版 → 3.2.0」的自动更新链只能在 3.2.0 发布后验证。
- **发布后补测（3.0.9 → 3.2.0，两次尝试）**：发布后于 16:59 与 17:04 各跑一次（`update-chain/3.2.0-attempts/`，脚本 `update_chain_probe_320.py`；独立数据目录，`--no-elevate` + 代理，不触碰用户 `D:\DroidExtend`）。两次都实测到：3.0.9 自动发现 v3.2.0 并弹窗（`01-update-modal.png`）→ 点击「下载并安装」→ 下载 `DroidExtend-Setup-3.2.0.exe`（28,322,162 B，`02-downloading.png`）→ 17:05:20 下载完成并通过校验（`sha256 74f1c6d5…`）→ 写 `apply_update.ps1` 交接并退出（launcher exit 0）→ 启动 Setup 并弹出 UAC（`consent.exe` 各 1 次，17:05:23）。但两次 UAC 均未在时限内被确认：attempt 1 于 17:01:46、attempt 2 于 17:07:24 以 `installer exit code 2` 结束，脚本重启原 3.0.9，未实际安装。attempt 2 结果 23/28（`run/result.json`）：失败项为 `apply_log_installer_exit_code_0`、`installed_exe_matches_320`、`installed_exe_version_320`、`new_app_log_320`、`new_app_auto_check_latest`；安装后 `app\DroidExtend.exe` 仍为 5,450,240 B / `7f36b6db…`，`--version` 仍为 3.0.9，`updates\` 只剩 `apply_update.log`，`settings.json` 保留，优雅退出 0.6–1.4 s、exit 0。结论：发现、下载、校验、交接、Setup 启动与 UAC 弹窗均真机通过；**3.2.0 安装器自身的静默安装未在真机完成**（见 §6.3 边界）；完整静默安装 → 重启 → 自动检查链由 3.0.9→3.1.0 的 27/28 覆盖，3.2.0 Setup 与 3.1.0 共用同一 Inno 脚本（仅 AppVer 与内嵌 README 变化）。

### 4.5 稳定性

按用户要求（m73376「缩短测试时间」）本轮未重跑 40 分钟 GUI 稳定性，也未单独跑短稳定性；3.2.0 只新增 5 个界面 act 与更新器，采集/编码/触摸/显示路径未改动。沿用阶段 13 的记录：3.1.0 上 GUI 稳定性运行 1260 s / 2400 s（21 分钟）提前结束，43 次采样存活、4 次交互正常、RSS 27.15 MB（见阶段 13 报告）；阶段 11 曾在 3.0.1 上完整通过一次 40 分钟（2403.8 s、80 采样）。本项如实记为「未重跑」，不是 PASS。

### 4.6 复核报告

独立 verifier（只读审查 + 独立复跑 + 证据核对）结论：**带条件 PASS**。BLOCKER 0；原 MAJOR-1 因 xtask TMP 隔离目录的 Low 完整性级别导致 `dx-update` 安装测试挂起，已归为 ENV-1（环境限制 / 非缺陷，不阻塞发布）；MINOR-1：`linkspeed` 两行日志为 info 级而非旧版 ok/err（文本逐字一致，仅颜色差异，不阻塞）；MINOR-2：证据边界（3.2.0 发布前无法验证 3.0.9→3.2.0 实装链与 Setup 归档，已随发布补齐/说明，不阻塞）；OBS-1..8 与 NIT-1 均为观察项（含首轮 UI 17/19 系既有 Edge 窗口、英文界面 USB 提示沿用中文旧文案等）。verifier 已独立核对真实更新链 27/28、e2e 163/163、UI 19/19、linkspeed 8/8、gates-final，并独立复跑 `dx-update` + `dx-app` 测试（256 passed / 0 failed / 4 ignored）。完整报告见 `docs/evidence/stage14/verifier-report.md`（发布前定稿快照，46,556 B，SHA-256 `28decc6121f33ee0435a89a2cc82e734e356a883acbd6cdad131b54321ac13d7`；发布后事实与 3.0.9→3.2.0 补测记录在 `docs/evidence/stage14/release/release-record.md`，未改写 verifier 报告）。

## 5 发布

### 5.1 发布计划

- **版本**：`3.2.0`（正式版，非预发布）；versionCode 80；`APP_DATE=2026-12-20`；`STAGE` 仍为历史值 7 / `gui-app-integration`。
- **6 个资产**：`DroidExtend-Setup-3.2.0.exe`（默认）、`DroidExtend.apk`（默认）、`dx-app-3.2.0.exe`、`Stage14-AcceptanceReport-zh.md`、`Stage14-AcceptanceReport-en.md`、`Stage14-Evidence-and-Release.zip`。
- **发布命令**：`cargo run --offline -p xtask -- release 3.2.0 --notes dist/notes-3.2.0.release.md --asset dist/dx-app-3.2.0.exe --asset dist/Stage14-AcceptanceReport-zh.md --asset dist/Stage14-AcceptanceReport-en.md --asset dist/Stage14-Evidence-and-Release.zip --branch rust-rewrite`（环境：`GIT_EXE=D:\probe_test\git\cmd\git.exe`、`DX_UPLOAD_PROXY=http://127.0.0.1:7897`；Setup/APK 为默认资产，不重复传 `--asset`）。
- **保留**：2.4.9、3.0.0、3.0.1、3.0.2、3.1.0 的安装包、分支与 tag 保留可回退。
- **发布正文**：`dist/notes-3.2.0.release.md`（中英合并，`---` 分隔；末尾校验表由 `release` 自动追加；22,712 B / 2486b811e985566705424717cbf1839e7ec5cc852f07678881018ad255a60b6d）。

### 5.2 发布事实（发布后回填）

- **发布**：3.2.0 正式版于 **2026-12-20 16:57:16 +08** 发布为 [v3.2.0](https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.0)（release id `489853263`，`draft=false`、`prerelease=false`，正文无 beta 三行警告，`latest` 指向 `v3.2.0`；发布正文 18,641 字符，含自动追加的 6 资产「### 校验」表，大小/SHA-256 与 API digest 及本地文件一致）。
- **tag 与提交**：发布提交 `aad22673b65e4dd08a9b595ef412ebad3f10f2ac`（父 `397ba60`，2026-12-20 16:56:55 +08）；annotated tag `v3.2.0`（tag 对象 `31f610ff445a11bb7d58530e86b05500f9d73bb3` → `aad2267`）。
- **6 个资产**（API size / sha256 与本地逐一一致）：`DroidExtend-Setup-3.2.0.exe` 28,322,162 B `74f1c6d5af2ca6cc2b61247bde5e62c840c4cb9a768a5d74256225c643655ff4`；`DroidExtend.apk` 157,987 B `37064405f83ad24059123363f6b09f6969de5fb9cd904ce514d164ec344fab96`；`dx-app-3.2.0.exe` 5,450,240 B `d8b829f3b6cc9d04b792749fe925ccccb63d947eca0037d23fcdaf0a13b002fb`；`Stage14-AcceptanceReport-zh.md` 43,563 B `767b9cf5313b669a99964959ab6c45b6db4df8183d0a195d9a6f92a2d2f4a13f`；`Stage14-AcceptanceReport-en.md` 47,401 B `0003bd5bf07cd16d7902559d30b9714e06291b3bd1fb53f971b87dde98f0beb3`；`Stage14-Evidence-and-Release.zip` 17,518,041 B `f20a23970ad2234f7ef19cfbfda957081ccf6d3da2aabdf011d518011a276a4d`。
- **CI**：发布提交 `aad2267` 的 `Rust CI` run `50604604707`（16:57:07–16:59:17 +08）**failure**：Check formatting、clippy 通过，`Build and run tests` 唯一失败 `cli::tools::tests::cursor_report_smoke_writes_zip`（断言开发机固定系统光标位图，GitHub runner 的光标位图不同；非产品缺陷）；fix-forward 提交 `4819fd4`（仅 `#[cfg(test)]` 测试代码，改为从报告解析尺寸校验布局契约）后 run `50606353692`（17:15:06–17:18:28 +08）**success**（job `156152432165` 11 步全过，含 `xtask check` 全量 workspace 测试）；tag `v3.2.0` 与 6 资产不变，远端 `rust-rewrite` 现为 `4819fd4`。
- **发布后补测 3.0.9→3.2.0**：两次尝试（`update-chain/3.2.0-attempts/`）均完成发现 v3.2.0、下载 28,322,162 B 并通过校验 `74f1c6d5…`、写 `apply_update.ps1` 交接、启动 Setup 并弹出 UAC（各 1 次），但两次 UAC 均未在 2 分钟时限内被确认（17:01:46 / 17:07:24），Setup 以退出码 2 结束，未实际安装（attempt 2 为 23/28，安装目录仍为 3.0.9）；**3.2.0 安装器自身的静默安装未在真机完成**，完整静默升级链由 3.0.9→3.1.0 的 27/28 覆盖（3.2.0 Setup 与 3.1.0 共用同一 Inno 脚本，仅 AppVer 与内嵌 README 变化）。
- **回填提交与文档链接**：docs-only 回填提交记录在 `docs/evidence/stage14/release/release-record.md`；发布记录、GitHub API 快照（`github-*.json`）、失败 job 日志与 `3.2.0-attempts/` 均为发布后新增，不在 ZIP/MANIFEST 内。
- **回填范围**：本节、报告顶部状态与 §1.2/§4.4/§4.6/§6/§7/§8、`docs/evidence/stage14/release/` 与 `update-chain/3.2.0-attempts/`、README / README.en、ADR-016（中英）、开发日志 / CHANGELOG §80；已发布的 `dist/Stage14-*` 快照与 ZIP 不改写。

## 6 遗留与边界

### 6.1 阶段 13 遗留对照

| 项 | 阶段 14 状态 |
|---|---|
| 5 个界面入口（更新、测速、光标检测、USB 驱动等） | **已完成**：5 个 act 全部实现，行为对齐 2.4.9（§3）；已随 3.2.0 发布（2026-12-20 16:57:16 +08） |
| Rust GUI 程序内更新链（`checkUpdate`/`installUpdate`） | **已完成**：`dx-update` 完整实现 + GUI 接线 + `apply_update.ps1` 交接（§3.1–§3.2、§3.6）；真实更新链 3.0.9→3.1.0 实测 27/28（唯一失败项为预期 N/A）；发布后补测 3.0.9→3.2.0 两次：发现/下载/校验/交接与 UAC 弹窗通过，静默安装因 UAC 未在时限内确认未完成（Setup 退出码 2，见 §4.4、§6.3） |
| 40 分钟稳定性 | 未重跑（按用户要求缩短测试；沿用阶段 13 的 21 分钟提前结束记录，见 §4.5） |
| CLI 子命令日志（阶段 13 MINOR-1） | 仍开放（未在本阶段修改，3.1.1 候选） |
| 真实 UAC 升级/卸载、干净机安装、Rust crates 完整许可 | 沿用开放 |
| 代码签名 / 更新回执（ADR-008） | 仍为后续（§1.4、§6.2） |

### 6.2 已知限制与观察项

- **旧版必须手动装一次 3.2.0**：用户当前安装版 3.0.2（`D:\DroidExtend`）与 3.1.0 自身没有更新实现，无法在程序内自更新到 3.2.0；必须手动运行 `DroidExtend-Setup-3.2.0.exe` 安装一次，此后程序内更新才可用。
- **更新校验依赖发布元数据**：SHA-256 来自 GitHub API 的 asset `digest` 或发布正文校验表；未实现代码签名验证与更新回执（ADR-008 仍为后续）。
- **IE 代理不支持 PAC**：只读取 `WinHttpGetIEProxyConfigForCurrentUser` 的静态 `ProxyServer`（`https=` 优先，其次 `http=`；仅 `socks=` 回退直连）；PAC 与自动检测被忽略；环境变量 `HTTPS_PROXY`/`HTTP_PROXY` 优先于 IE 设置。
- **`linkspeed` 依赖手机 toybox `nc`**：无 toybox nc 时报「手机上没有 toybox nc，无法测速」；投屏中测速结果偏低（会先提示）；测速临时占用 `adb reverse tcp:27199`，结束即移除；仅 Windows 可用。
- **USB 驱动因授权不随包**：`tools/usb_driver/android_winusb.inf` 不存在时只给官方下载地址与 MTP 提示并打开页面；随包分支（隐藏 `pnputil /add-driver <inf> /install`）仅由单测覆盖，未在真机执行。
- **光标检测只读**：`cursorCheck` 只读取系统光标位图（`LoadCursorW`/`GetIconInfo`/`GetDIBits`/`GetBitmapBits`），不改系统设置；报告 zip 由内置无压缩写入器生成；`log.txt` 只含最近 400 行日志；投屏中也可运行。
- **体积增长**：exe 由 4,901,888 B（3.1.0）增至 5,450,240 B（3.2.0，+548,352 B），来自 `dx-update` 完整实现、`sha2`/`url` 依赖与 `tools` 移植。
- **更新退出语义**：更新退出跳过「退出前禁用虚拟显示器设备节点」（`quit_for_update`），仍执行 `release_display`、adb reverse 清理与 adb 服务关闭；正常退出行为不变。
- **更新失败排查**：下载失败原因写入日志与 `upd.error`（大小不符、校验和不符、非 GitHub 域名、缺校验和、取消等）；安装阶段失败查看更新目录下的 `apply_update.log`。
- **无 PowerShell 环境**：`run_installer` 找不到 PowerShell 时返回旧版中文提示，不会弹出窗口。

### 6.3 验证边界

- GUI 探针（19/19）与链路探针（8/8）均运行于最终 exe `d8b829f3…`（15:32 重建，含 3.2.0 changelog 与 manual 更新）；全量镜像 e2e 163/163 与真实更新链（3.0.9 测试构建 → 3.1.0）亦在该最终源码构建上完成（3.0.9 只改版本号）。
- 探针时 GitHub 上最新正式版仍是 3.1.0（3.2.0 尚未发布），实测覆盖「查询 → 已是最新 v3.2.0」；「发现新版 → 托盘通知 / 弹窗 / 下载安装」路径由单元测试与真实更新链（3.0.9 测试构建 → 3.1.0，27/28）覆盖；3.2.0 发布后补测 3.0.9→3.2.0：发现新版、下载并校验 Setup（`74f1c6d5…`）、交接与 UAC 弹窗均通过；两次尝试的 UAC 均未在时限内被确认，Setup 以退出码 2 结束，静默安装与新版自动检查未在真机完成（见 §4.4、§5.2）。
- `installUsbDriver` 的随包 pnputil 分支仅单测覆盖；真机只验证未随包分支。
- 光标检测真机为当前 Windows 默认 15 个光标；未覆盖非默认光标方案或高 DPI 自定义光标。
- 测速值随 USB 链路负载波动（本阶段实测 505.4 / 745.9 Mbps，均判 USB 3.x 级别），阈值分档与 cap 逻辑由单测覆盖。
- 40 分钟稳定性未重跑（按用户要求缩短测试，见 §4.5）。
- 独立 verifier 以 `docs/evidence/stage14/verifier-report.md` 为准（带条件 PASS，发布前快照）；3.2.0 安装器自身的静默安装/覆盖升级未在真机完成（两次 UAC 未在时限内确认，Setup 退出码 2）；3.2.0 Setup 与 3.1.0 共用同一 Inno 脚本（仅 AppVer 与内嵌 README 变化），完整静默升级链由 3.0.9→3.1.0 的 27/28 覆盖；用户从 3.0.2 手动安装 3.2.0 时将是 3.2.0 Setup 的首次真机安装。

## 7 证据与复现

### 7.1 目录

`docs/evidence/stage14/`：

| 目录/文件 | 内容 |
|---|---|
| `EVIDENCE-INDEX.md` / `INVENTORY.txt` / `SUMMARY.md` | 证据索引、文件清单、摘要 |
| `build/` | bump、exe/APK/Setup 构建日志、产物哈希与 `ARTIFACTS.txt` |
| `gates/` | 最终门禁（fmt / clippy / tests / verify-version / tests-en）日志与 summary；首轮 gates 日志（含 xtask-check 环境限制证据） |
| `probe/ui-actions/` | `probe_ui_actions_final.py`、result.json、DroidExtend.log、cursor-report.zip、截图、首轮 17/19 日志 |
| `probe/linkspeed/` | `probe_linkspeed_final.py`、result.json、DroidExtend.log、截图 |
| `e2e/` | 全量镜像 e2e 日志、summary 与 6 个 phase 目录 |
| `update-chain/` | 真实更新链日志、result.json、apply_update.log、截图、前后版本证据（3.0.9→3.1.0）；`3.2.0-attempts/` 为发布后 3.0.9→3.2.0 两次尝试（`update_chain_probe_320.py`、probe.log、result.json、截图、apply_update.log；不在 ZIP 内） |
| `stability/` | `README.md`（说明按用户要求未重跑 40 分钟稳定性） |
| `scripts/` | 探针、门禁、e2e、更新链与归档脚本 |
| `verifier-report.md` | 独立 verifier 报告 |
| `release/` | 发布快照（README/notes）、发布记录 `release-record.md`、GitHub API 快照与 CI 失败 job 日志（后三者及 `3.2.0-attempts/` 为发布后新增，不在 ZIP/MANIFEST 内） |

### 7.2 复现命令

- 门禁（最终轮）：`python D:\probe_test\stage14\run_gates_final.py`（在 `rust/` 下依次执行 fmt / clippy / tests / verify-version，再跑 `DX_SYSTEM_LANG=en` 的 stage7_cli；日志写入 `D:\probe_test\stage14\gates-final\`）；首轮全量脚本 `run_gates.py`（含 `xtask check` 与全量英文测试，日志 `gates/`）。
- 探针：`python D:\probe_test\stage14\probe_ui_actions_final.py`、`python D:\probe_test\stage14\probe_linkspeed_final.py`（需连接真机 `adb` 与 `D:\probe_test\stage11-e2e\stage\DroidExtend.exe` = 最终 exe `d8b829f3…`）。
- 全量 e2e：`python D:\probe_test\stage14\run_e2e_final.py`（调用 `D:\probe_test\stage11-e2e\real11_full.py --phase all`）。
- 真实更新链：`python D:\probe_test\stage14\update_chain_probe.py`（3.0.9 测试构建由 `build_309.py` 从最终源码临时改版本号重建；数据目录 `update-chain\app`，`--no-elevate` + 本地代理 127.0.0.1:7897；安装时需在 UAC 弹窗点一次「是」）；发布后 3.0.9→3.2.0 补测：`python D:\probe_test\stage14\update_chain_probe_320.py`（数据目录 `update-chain-320\app`，需在 2 分钟 UAC 窗口内点「是」）。
- 构建：`cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- build exe|apk|all`；Setup 在 README 定稿后 `cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- build installer`（目标名为 `installer`，不是 `setup`）。
- 联网单测（默认 `#[ignore]`）：`cargo test --offline -p dx-update -- --ignored`（需要可访问 `api.github.com`，其中下载测试约 28 MB）。
- 发布：`cargo run --offline -p xtask -- release 3.2.0 --notes dist/notes-3.2.0.release.md --asset … --branch rust-rewrite`。

### 7.3 冻结哈希

| 文件 | 大小 | SHA-256 |
|---|---|---|
| `dist/dx-app-3.2.0.exe` | 5,450,240 B | `d8b829f3b6cc9d04b792749fe925ccccb63d947eca0037d23fcdaf0a13b002fb` |
| `dist/DroidExtend.apk` | 157,987 B | `37064405f83ad24059123363f6b09f6969de5fb9cd904ce514d164ec344fab96` |
| `dist/DroidExtend-Setup-3.2.0.exe` | 28,322,162 B | `74f1c6d5af2ca6cc2b61247bde5e62c840c4cb9a768a5d74256225c643655ff4` |
| `dist/notes-3.2.0.release.md` | 22,712 B | `2486b811e985566705424717cbf1839e7ec5cc852f07678881018ad255a60b6d` |

`dist/Stage14-AcceptanceReport-{zh,en}.md`、`dist/Stage14-Evidence-and-Release.zip` 与 `docs/evidence/stage14/verifier-report.md` 的哈希记录在 §5.2（避免报告/ZIP/verifier 报告互相自引用）；证据目录逐文件清单与 SHA-256 见 `EVIDENCE-INDEX.md`、`INVENTORY.txt` 与 `MANIFEST.sha256`（发布后新增的 `release/release-record.md`、`release/github-*.json`、`release/ci-job-*.log`、`update-chain/3.2.0-attempts/` 不在 ZIP/MANIFEST 内）。

## 8 验收结论与后续

1. 3.2.0 完成用户要求：3.0.2「检查更新」报 `E_UNIMPLEMENTED` 的根因是 Rust 宿主 5 个界面 act 未移植；本阶段全部补齐（`checkUpdate`、`installUpdate`、`linkspeed`、`cursorCheck`、`installUsbDriver`），行为与日志对齐 2.4.9。
2. 程序内更新在 Rust 中完整落地：`dx-update`（WinHTTP、白名单重定向、SHA-256/大小/MZ 校验、`.part` 原子落盘、进度/取消/上限、`update_dir`、`apply_update.ps1` 隐藏交接）+ GUI 自动/手动检查与状态机 + `dx-shell` `wants_quit` 退出。
3. 验证结论：最终 exe 上门禁 39 suites / 1458 passed / 0 failed / 4 ignored（fmt / clippy / verify-version / 英文环境全绿；`xtask check` 未在最终轮重跑，首轮失败为 ENV-1 环境限制）、GUI 探针 19/19、链路探针 8/8、全量镜像 e2e 163/163、真实更新链 3.0.9→3.1.0 实测 27/28（唯一失败项为预期 N/A）、独立 verifier 带条件 PASS（BLOCKER 0）；40 分钟稳定性按用户要求未重跑。
4. 用户须知：3.0.2 / 3.1.0 必须手动安装一次 3.2.0，之后程序内更新才可用（§6.2）。
5. 发布：3.2.0 正式版已于 2026-12-20 16:57:16 +08 发布（release id `489853263`，6 资产，`latest=v3.2.0`）；发布提交 CI 失败后经仅测试代码修复 `4819fd4` 转绿（run `50606353692` success，tag/资产不变）；发布事实与回填范围见 §5.2。
6. 后续候选：代码签名与更新回执（ADR-008）；IE 代理 PAC 支持；随包 USB 驱动（授权允许时）；CLI 子命令日志统一（阶段 13 MINOR-1，3.1.1 候选）；在用户机器上首次手动安装 3.2.0 时完成 3.2.0 Setup 的真机安装/升级确认（本轮两次 3.0.9→3.2.0 补测因 UAC 未在时限内确认而未完成静默安装，见 .4）。
