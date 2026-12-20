# DroidExtend 阶段 16（v3.2.2）独立验证报告

> **状态：定稿 v1.1（2026-12-21 02:30，verifier）** —— 只读代码审查、独立复跑（dx-display 79 passed + clippy）、证据核对、最终 e2e（163/163）、最终冻结 Setup（28,338,063 B）与 3.2.1→3.2.2 真机升级（20/20）核对均已完成。结论：**带条件 PASS**（BLOCKER 0、MAJOR 0、MINOR 2、OBS 8、NIT 0）；剩余条件仅为**发布后回填**（ZIP、报告快照哈希、发布事实、CI、回填提交，由 lead 在 release-record 与 docs 回填）以及 MINOR-1 的边界说明。本报告不写自身/ZIP/发布事实/回填提交的哈希；Setup 与产物哈希为发布前冻结值，已由 verifier 实测复核。

| 项 | 内容 |
| --- | --- |
| 日期 | 2026-12-21 |
| 仓库 / 分支 | `D:\dsh projects\droid-extend`，`rust-rewrite`，HEAD `d6c173e`（未提交改动 16 文件，`git diff --stat`：16 files changed, 635 insertions(+), 66 deletions(-)） |
| 目标版本 | v3.2.2（versionCode 82，`APP_DATE="2026-12-21"`） |
| 执行者 | stage16-verifier（独立验证子代理） |
| 权限与约束 | 只读审查 + 独立测试。不修改仓库源码与 lead 证据；不 `git commit/push`；不重建 exe/APK/Setup；不碰 `dist/` 里的 Setup/APK/报告快照/ZIP；不重启机器/手机；不跑 `cargo xtask check` 全套；写范围仅本报告（`docs/evidence/stage16/verifier-report.md` 与 `D:\probe_test\stage16\verifier-report.md` 副本） |
| 用户反馈 | m75261（2026-12-21 01:03）3.2.1 日志：「驱动操作没有成功：Microsoft PnP 工具」「准备拓展屏失败: vdd: 设备节点存在，但屏幕未激活」；m75339：「修复吧 然后那些日志开头就要点出修复了什么 详细的日志写在后面就行」 |
| 审查对象 | `git diff`：`rust/dx-display/src/vdd.rs`、`win32.rs`、`display.rs`、`rust/dx-app/src/cli/gui.rs`、4 个 assets、`tools/installer/DroidExtend.iss`、版本 bump（`rust/Cargo.toml`、`rust/Cargo.lock`、`rust/dx-core/src/version.rs`、`android/AndroidManifest.xml`、3 个契约测试）、docs/notes/README/ADR/开发日志 |
| 最终产物 | `dist/dx-app-3.2.2.exe` 5,573,632 B `50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649`；`dist/DroidExtend.apk` 157,987 B `4f679f7bb6b2f418d043636079bb4e5f244eaebb8cc7f451da2735fa2de26d99`（vc82）；`dist/DroidExtend-Setup-3.2.2.exe` **28,338,063 B `0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697`**（02:17:28 冻结）；`dist/notes-3.2.2.release.md` 21,671 B `79930d26aa408365154f2c5af76061c8e57684f903ff590b5a360c01e23fae4a` |
| 独立复跑 | `cargo test --offline -p dx-display`：exit 0，**79 passed / 0 failed / 0 ignored**（4.93 s）；`cargo clippy --offline -p dx-display --all-targets`：exit 0（2.11 s，无 warning） |
| 关键数字 | gates 39 suites / 1473 passed / 0 failed / 4 ignored（中英一致）；提权扩展屏探针 21/21；全量镜像 e2e **163/163**；3.2.1→3.2.2 真机升级 **20/20**；Setup 预演与最终复跑各 20/20 |
| 格式参照 | `docs/evidence/stage15/verifier-report.md`、`docs/阶段15-图标托盘激活与安装目录修复.md` |

## 修复了什么（用户 m75339 要求开头先写修复摘要）

- **跨重启被禁用的虚拟屏节点无法启用**：3.1.0 去 PowerShell 后开关/重启设备节点只走 `pnputil`；前一晚「退出时彻底关闭虚拟屏」（`vdd_off_mode=deep`）会让 `ROOT\DISPLAY\0001` 跨重启被禁用（problem 22），提权下 `pnputil /enable-device` 仍返回退出码 1167「设备没有连接」。3.2.2 在 `pnputil` 失败且不是 `UAC_CANCELLED(1223)` / `EXIT_NO_NODE(4)` 时，经隐藏窗口（`CREATE_NO_WINDOW`）的 `powershell.exe -NoProfile -NonInteractive -Command` 回退 `Enable-PnpDevice` / `Disable-PnpDevice -Confirm:$false`（按实例 ID、校验 `Status`）；日志写「pnputil 没能切换设备状态，改用 PowerShell 再试一次。」（重启为「pnputil 没能重启设备，改用 PowerShell 再试一次。」）；两边都失败时错误同时保留 pnputil 与 PowerShell 详情。
- **驱动错误乱码且只剩标题行**：`pnputil` 输出按系统 OEM 代码页（中文 Windows 为 GBK/936）解码（`GetOEMCP` + `MultiByteToWideChar`），去掉「Microsoft PnP 工具 / Microsoft PnP Utility」标题行并合并非空行；GUI 日志把 `first_line()` 改为 `message_summary()`，驱动安装/卸载/彻底关闭/禁用节点失败都输出完整原因。
- **错误信息只剩「设备节点存在，但屏幕未激活」**：`display.rs` 的 `extend_inner` 把 `ensure_on` 的完整错误（如「自动启用虚拟屏失败：…」）拼进错误 `{summary_line}；{detail}`。

## 1 范围与方法

1. 以 `git diff`（HEAD `d6c173e`）通读全部 16 个未提交文件，逐项核对 STAGE16_FACTS.md 的「代码修复」描述与源码行号（§3、§4）。
2. 对照阶段 15 报告/文档格式与 `docs/evidence/stage15/verifier-report.md`，并抽查阶段 16 中英文报告、ADR、开发日志、CHANGELOG、README、`dist/notes-3.2.2.release.md` 与 4 个资产文件的开头修复摘要、编码/换行/行尾空白/末尾换行与占位符（§3.5、§6.8）。
3. 独立复跑：在 `D:\dsh projects\droid-extend\rust` 下执行 `cargo test --offline -p dx-display` 与 `cargo clippy --offline -p dx-display --all-targets`（未跑 workspace 全套与 `cargo xtask check`，按要求避免卡住；未重启机器/手机）。
4. 证据核对：`D:\probe_test\stage16\gates\`（summary/clippy/fmt/verify-version/tests/tests-en）、`gates\tests.log` 与 `tests-en.log` 计数复核、`extend\result.json` + `probe.log`、`D:\probe_test\admin_service.log` 中 1167 真机记录、`D:\probe_test\stage16\e2e-final.log` + `e2e-minor1-rerun.log` + `D:\probe_test\stage11-e2e\evidence\real-full\summary.json`（独立重算 checks 计数）、`D:\probe_test\stage16\upgrade\result.json`（独立重算 checks 计数）、`dist\dx-app-3.2.2.exe` / `dist\DroidExtend.apk` / `dist\DroidExtend-Setup-3.2.2.exe` / `dist\notes-3.2.2.release.md` 的大小与 SHA256 实测。
5. 占位符扫描：对阶段 16 中英文档、ADR（中英）、开发日志、CHANGELOG.en、README（中英及 rust/）、`dist/notes-3.2.2.release.md` 统计模板占位符，对照 STAGE16_FACTS.md 的占位符清单（02:29 复查：阶段 16 中英报告与 notes 均已清零；ADR/开发日志/CHANGELOG 仅余发布后回填类占位符）。

## 2 结论

**总体：带条件 PASS（定稿 v1.1）。**

| 项 | 结论 |
| --- | --- |
| 跨重启禁用节点回退（vdd.rs） | **PASS**：`pnputil` → 条件回退隐藏 PowerShell 的 `Enable-PnpDevice`/`Disable-PnpDevice`（按 owned 实例 ID、校验 Status）、`UAC_CANCELLED(1223)`/`EXIT_NO_NODE(4)` 不回退、失败保留两侧详情；开关 30 s / 重启 40 s 超时；7 个新单测通过 |
| OEM 代码页解码（win32.rs） | **PASS**：`oem_code_page()`（`GetOEMCP`）+ `decode_oem()`（`MultiByteToWideChar`），空字节/ASCII/GBK（「工具」「设备没有连接。」）单测通过；空输入与失败回退 `from_utf8_lossy` |
| 错误拼接（display.rs） | **PASS**：`extend_inner` 在状态非 Ready 时拼接 `ensure.message`，去重且不丢原有 summary |
| GUI 完整错误（gui.rs） | **PASS**：`first_line()` 已替换为 `message_summary()`（合并全部非空行），4 处调用点全部更新，无残留 `first_line` 调用 |
| 日志/文档开头先写修复摘要（m75339） | **PASS**：`changelog_zh/en.txt` 顶部 v3.2.2 条目以修复开头；`manual_zh/en.txt` 新增 3.2.2 FAQ；`dist/notes-3.2.2.release.md` 首行标题 +「## 修复了什么」置于详细内容之前；阶段 16 中英文报告均以「修复了什么」开头；`开发日志.md` §82 以「修复摘要」开头 |
| 版本 bump / 资产 / ISS | **PASS**：3.2.2 / versionCode 82 全仓一致（`verify-version` 日志 `PASS (3.2.2, versionCode 82, 24 literals checked)`）；`DroidExtend.iss` 仅 `AppVer` 3.2.2；APK 契约测试期望 vc82/3.2.2 |
| 独立复跑 | **PASS**：dx-display 79 passed / 0 failed；clippy exit 0 |
| 闸门与探针证据 | **PASS**：39 suites / 1473 passed / 0 failed / 4 ignored（中英一致）；extend 探针 21/21；1167 真机记录存在；exe/APK 哈希实测一致 |
| e2e（最终 exe） | **PASS 163/163**：mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22（02:04:54–02:09:20，含 minor1 重跑；`summary.json` 含 note；verifier 独立重算合计 163/163、exe `50723fe4…`）；首轮 minor1 18/22 为用户真实自启任务干扰，已按 MINOR-2 流程复跑并恢复，MINOR-2 已解决 |
| 最终 Setup | **PASS 冻结**：`dist/DroidExtend-Setup-3.2.2.exe` 28,338,063 B `0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697`（2026-12-21 02:17:28，内嵌 02:17 定稿 README；冻结前预演 20/20，最终 Setup 复跑 20/20）；verifier 实测大小与 SHA256 一致 |
| 3.2.1→3.2.2 安装器真机升级 | **PASS 20/20**（`D:\probe_test\stage16\upgrade\result.json`，02:18:08–02:18:14，最终 Setup）：pre 3.2.1 exe `8789a59d…` 5,522,944 B icons 1、lnk args `gui`、无 DroidExtend 进程 → Setup `/SILENT /NORESTART` rc=0 2.70–2.71 s → post 注册表 DisplayVersion 3.2.2、InstallLocation/App Path 仍 `D:\DroidExtend`、desktopicon 保留、Deselected 空、lnk args 仍 `gui`、exe `50723fe4…` 5,573,632 B、`--version` 3.2.2、icons 1、安装的 APK == `4f679f7b…`、无新顶层目录；非提权冒烟窗口 0.20 s 出现、日志 `DroidExtend v3.2.2`、WM_CLOSE 后 1.78 s 退出 0、日志含「收尾完成，退出。」；`D:\DroidExtend` 现为 3.2.2 |
| 发布事实 / ZIP / 报告快照哈希 | **待发布后回填**（由 lead 在 release-record 与 docs 回填；本报告不写这些哈希） |
| 分级 | **BLOCKER 0；MAJOR 0；MINOR 2；OBS 8；NIT 0** |

**结论表述**：核心代码改动方向正确、范围受控（只动显示驱动层与 GUI 错误摘要/资产/版本），未发现阻塞发布的缺陷；PowerShell 回退的引号转义、隐藏窗口、仅 owned 节点、1223/4 不回退、超时与错误拼接均经代码核对与单测覆盖。全部验证条件（闸门、探针、e2e 163/163、最终 Setup 冻结、升级 20/20）已闭环；带条件部分仅剩**发布后回填**（ZIP、报告快照哈希、发布事实、CI、回填提交）与 **MINOR-1 的边界说明**（产品回退脚本成功路径真机未触发，由单测/集成测试与 1167 真机独立命令验证覆盖）。

## 3 逐项审查结论

### 3.1 PowerShell 回退安全性（`rust/dx-display/src/vdd.rs`）— PASS

- **触发条件**：`should_fallback_to_powershell(code)`（`vdd.rs:505-507`）：`!matches!(code, 0 | UAC_CANCELLED | EXIT_NO_NODE)`，其中 `UAC_CANCELLED=1223`（`vdd.rs:44`）、`EXIT_NO_NODE=4`（`vdd.rs:48`）。0 成功不回退；1223/4 明确不回退；其余（1167、1、5 等）回退——与 STAGE16_FACTS 一致，单测 `fallback_is_used_for_pnputil_refusals_but_not_for_clear_conditions` 断言 0/1223/4 不回退、1167/1/5 回退。
- **只对 owned 节点**：`set_enabled_impl`/`set_enabled_fast_impl`/`restart_device_impl` 的 `ids = self.node_ids()` 来自 `Vdd::device_nodes()`（`vdd.rs:209-214`）→ `win32::enumerate_display_nodes()` 后 `filter(ownership::is_our_node)`（按硬件 ID `Root\MttVDD`，ADR-006），不会对其他 PnP 设备或其节点执行 `Enable-PnpDevice`/`Disable-PnpDevice`；`ids.is_empty()` 直接 `no_node`（EXIT_NO_NODE=4），不进入 pnputil/PS。
- **引号注入**：`ps_single_quote`（`vdd.rs:510-512`）把实例 ID 包成单引号并 `replace('\'', "''")`；`toggle_ps_body`（`vdd.rs:516`）/`restart_ps_body`（`vdd.rs:566`）只把这些字面量放进 `$ids = @(...)`，命令体为静态模板，**不含任何双引号**；`run_ps_body`（`vdd.rs:401`）通过 `std::process::Command` 的 `args` 逐参数传递（不经过 `cmd.exe` 二次解析）。脚本内不拼接未转义文本；单测 `toggle_ps_script_quotes_ids_and_switches_cmdlets` 用 `ROOT\DISPLAY\O'Brien` 断言输出 `'ROOT\DISPLAY\O''Brien'`。
- **隐藏窗口**：`run_capture`（`vdd.rs:311`）复用 `CREATE_NO_WINDOW`（`vdd.rs:305`，`creation_flags`），`run_ps_body` 另加 `-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden`；stderr 也被管道捕获并在独立线程读取（避免管道写满阻塞）。extend 探针审计 134 样本 `no_visible_console_windows=[]`、`no_shell_child_processes=[]`（但本轮未触发回退，见 MINOR-1）。
- **超时**：`PNPUTIL_TIMEOUT=20s`（`vdd.rs:791`）、`PS_TOGGLE_TIMEOUT=30s`（`vdd.rs:794`）、`PS_RESTART_TIMEOUT=40s`（`vdd.rs:796`）；`run_capture` 超时 `kill()`+`wait()` 后返回 `timed_out=true` 与已收集字节；`run_ps_body` 超时返回 `(1, "PowerShell 执行超时")`；`run_pnputil_nodes_with` 采样超时把退出码记 1 并在文本追加 `pnputil {flag} {id} 超时`（`vdd.rs:704-709`）。
- **回退日志**：`run_toggle_nodes_with`（`vdd.rs:721-751`）在找到 PowerShell 后、执行前调用 `log("pnputil 没能切换设备状态，改用 PowerShell 再试一次。")`（`vdd.rs:740`）；`run_restart_nodes_with`（`vdd.rs:759-788`）`log("pnputil 没能重启设备，改用 PowerShell 再试一次。")`（`vdd.rs:777`）。找不到 PowerShell 时不打该日志，错误文本追加「（找不到 PowerShell，无法回退重试）」（`vdd.rs:734-738`、`771-775`）。
- **PS 脚本逻辑**：`toggle_ps_body` 按开/关选 `Enable-PnpDevice`/`Disable-PnpDevice`（`-InstanceId $id -Confirm:$false -ErrorAction Stop`），异常走 catch 输出 `id|error|message` 并 `$bad++`；随后最多 20 次×250 ms 轮询 `Get-PnpDevice` 的 `Status`（开：`$d -and $st -eq 'OK'`；关：`-not $d -or $st -ne 'OK'`）；`$bad -gt 0` 时 `exit 5`，否则 `exit 0`。`restart_ps_body` 为禁用 → 等 700 ms → 启用 → 轮询 20×250 ms 校验 `OK`。`ps_failure_detail`（`vdd.rs:616`）把 `|disable-error|`/`|enable-error|`/`|error|`/`|状态` 行转成中文可读详情，空则「退出码 N」。
- **失败信息**：两边都失败时 `run_toggle_nodes_with`/`run_restart_nodes_with` 返回 `ps_code` 与 `"pnputil 失败（退出码 {code}）：{pnputil 详情}；PowerShell 回退也失败（退出码 {ps_code}）：{ps 详情}"`（`vdd.rs:745-750`、`782-787`）；`set_enabled_impl` 经 `toggle_failure_message`（`vdd.rs:662-674`）保留原文（对非 1223/4 走 `pnputil_failure_message`→`clean_pnputil_output` 幂等），`ensure_on`（`vdd.rs:1153-1165`）再加前缀「自动启用虚拟屏失败：{detail}」。单测 `fallback_reports_both_failures_when_powershell_cannot_fix_the_node` 用 `whoami.exe` 冒充 pnputil + 真实 powershell 跑不存在的节点，断言日志、两侧失败文本与实例 ID。
- **未误用回退**：`set_enabled` 无管理员权限时在 `set_enabled_impl` 入口即返回 `admin_required`（`vdd.rs:872-875`），不会进入 pnputil 或 PS；`install`/`uninstall` 路径未改。

### 3.2 OEM 代码页解码（`rust/dx-display/src/win32.rs`）— PASS

- 新增 `GetOEMCP` 与 `MultiByteToWideChar` 的 kernel32 声明。
- `oem_code_page()`（`win32.rs:1131`）返回 `GetOEMCP()`；`decode_oem(bytes: &[u8]) -> String`（`win32.rs:1142`）：空字节返回空串；`MultiByteToWideChar(cp, 0, …, null_mut(), 0)` 取所需长度，`<=0` 或二次调用 `<=0` 时回退 `String::from_utf8_lossy`；成功则 `OsString::from_wide(&wide).to_string_lossy()`。
- `run_capture` 返回 stdout+stderr 原始字节（stderr 非空时若 stdout 未以 `\n` 结尾则补一个 `\n` 再拼接）；`run_direct` 用 `decode_oem(&bytes)` 解码；`run_ps_body` 对 PS 输出优先合法 UTF-8、否则 `decode_oem`。
- 单测 `decode_oem_keeps_ascii_and_uses_the_oem_code_page`：空串、纯 ASCII；在 `oem_code_page()==936` 时断言 GBK `Microsoft PnP \xb9\xa4\xbe\xdf` → 「Microsoft PnP 工具」、GBK「设备没有连接。」→ 正确中文。本机（中文 Windows，CP936）dx-display 单测全绿，该断言实际执行。
- `clean_pnputil_output`（`vdd.rs:470-487`）去空行与「Microsoft PnP 工具 / Microsoft PnP Utility」（忽略大小写）后以空格合并；`pnputil_failure_message` 在其为空时回退「{前缀}（退出码 {code}）」（单测 `pnputil_failure_message_drops_banner_and_joins_lines` 覆盖）。既有的 `pnputil_failure_message_prefers_output_and_falls_back_to_exit_code` 仍通过。

### 3.3 错误拼接（`rust/dx-display/src/display.rs`）— PASS

- `extend_inner`（`display.rs:704-718`）：`let ensure = self.vdd.ensure_on(log);` 后若 `st.state != VddState::Ready`，先 `log_foreign`，再取 `summary_line(st.state)`，当 `ensure.message` 去空白非空且 `!msg.contains(detail)` 时拼为 `{msg}；{detail}` 返回 `DxError::vdd(msg)`。
- 不吞错：原实现 `let _ = self.vdd.ensure_on(log);` 被替换；`ensure.message` 为空（如状态非 Ready 但 ensure 成功）时行为与旧版一致（只报 summary）。
- 去重逻辑避免「summary 与 detail 相同」时重复；拼接口径与 `ensure_on` 的「自动启用虚拟屏失败：…」/安装失败 message/「设备已启用，但虚拟屏没有重新出现。」兼容。
- 未发现其他调用点需要同步（`display.rs:944` 透传 `vdd.ensure_on`，`display.rs:704` 已用返回值）。

### 3.4 GUI 完整错误（`rust/dx-app/src/cli/gui.rs`）— PASS

- `first_line()` 改为 `message_summary(text: &str) -> String`（`gui.rs:254`）：`lines()` → `trim` → 过滤空行 → `join(" ")`；旧实现只取首个非空行。
- 4 处调用点全部替换：`task_install_driver` 驱动操作失败（`gui.rs:3078-3081`）、`task_uninstall_driver`（`gui.rs:3100`）、`task_vdd_off` 彻底关闭失败（`gui.rs:3196-3202`）、`GuiBackend` 退出时禁用节点失败（`gui.rs:3642-3645`）；`grep first_line` 在 `gui.rs` 已无调用（仅 `media.rs` 的无关 `first_line` 与 `replace_first_line`）。
- 完整原因落点：`op.message` 为空时取 `op.log`；pnputil 输出已由 `clean_pnputil_output` 合并成单行，多行扩展屏错误经 `message_summary` 合并，GUI 日志面板可见完整原因。
- 单测未针对 `message_summary` 新增（纯函数、简单）；dx-app 其余单测由 lead 的 workspace 闸门覆盖（39 suites）。`APP_DATE` 改为 `2026-12-21`（`gui.rs:66`）。

### 3.5 开头先写修复摘要（m75339）— PASS

- `rust/dx-app/assets/changelog_zh.txt` / `changelog_en.txt`：顶部新增 `v3.2.2  (2026-12-21)` 条目，前两条为「修复：…」；应用内 changelog 第一屏即修复摘要。
- `rust/dx-app/assets/manual_zh.txt` / `manual_en.txt`：在第六节末新增 3.2.2 FAQ（Q 复述用户症状、A 以「3.2.2 修的就是这个」开头）。
- `dist/notes-3.2.2.release.md`：首行标题 `# DroidExtend 3.2.2 — 阶段 16：修复跨重启后虚拟屏无法启用与错误信息`，首段总述后紧跟 `## 修复了什么` 三条，详细内容在其后；英文部分以 `---` 分隔。
- `docs/阶段16-修复跨重启后虚拟屏无法启用与错误信息.md` 与英文版：标题后即 `## 修复了什么` 三条；`开发日志.md` §82（6515 行起）以「修复摘要」开头；`ADR.md` 新增 ADR-018。

### 3.6 版本 bump / 资产 / ISS — PASS

- `rust/Cargo.toml` `[workspace.package] version = "3.2.2"`；`rust/Cargo.lock` 22 行版本变化；`android/AndroidManifest.xml` versionCode 82 / versionName 3.2.2；`tools/installer/DroidExtend.iss` 仅 `#define AppVer "3.2.2"`（安装器逻辑与 3.2.1 相同）。
- `rust/dx-core/src/version.rs`、`rust/dx-core/tests/stage1_contract.rs`、`rust/dx-device/src/apk/tests.rs`、`rust/dx-device/tests/stage2_contract.rs` 版本字面量同步到 3.2.2 / 82；`STAGE` 仍为 7、`STAGE_NAME` 仍为 `gui-app-integration`（未改）。
- lead 闸门 `gates/verify-version.log`：`version check: PASS (3.2.2, versionCode 82, 24 literals checked)`。
- 本机实测 `dist/dx-app-3.2.2.exe`：5,573,632 B，SHA256 `50723fe4…37649`；`dist/DroidExtend.apk`：157,987 B，SHA256 `4f679f7b…26d99`；`dist/DroidExtend-Setup-3.2.2.exe`：28,338,063 B，SHA256 `0b337d7b…57697`（LastWriteTime 2026-12-21 02:17:28）——与 lead 提供值一致。

### 3.7 回归/遗漏检查 — PASS（附 OBS）

- `grep run_pnputil_nodes` 无残留旧函数引用（已改名为 `run_pnputil_nodes_with`，包装调用方为 `run_toggle_nodes_with`/`run_restart_nodes_with`）；`clippy -p dx-display --all-targets` exit 0，无 dead_code/unused 警告。
- 其它调用 `run_toggle_nodes` 的路径仅 `set_enabled_impl`（`vdd.rs:880`）与 `set_enabled_fast_impl`（`vdd.rs:966`），均传入日志回调；`restart_device_impl`（`vdd.rs:1022`）传日志回调；`ensure_on` 的 `set_enabled(true, log)` 透传日志。
- 行为回归面：`install`/`uninstall` 脚本路径（`run_ps_file`）改用 `run_direct` 的新解码（OEM），旧版为 UTF-8 lossy——对中文 Windows 是修复，英文系统 ASCII 不变；`run_ps_file` 优先读取脚本日志文件（UTF-8，`read_text_lossy`），未受 OEM 解码影响。
- 新增 7 个单测全部在 `vdd::tests`（banner 合并、回退条件、开关 PS 脚本转义/校验、重启 PS 脚本、失败详情格式化、无 PowerShell 时错误、PS 失败双侧错误），另 1 个 `win32::tests` GBK 解码单测；独立复跑 79 passed。

## 4 发现列表

### BLOCKER

无。

### MAJOR

无。

### MINOR

- **MINOR-1（边界说明，不要求补测）产品自带回退脚本的成功路径本轮真机未触发**：extend 探针（`extend/result.json`）`node_auto_reenabled` 的 detail 为 `reenabled by product (fallback_used=False)`（同一次开机内 `pnputil /enable-device` 直接成功）；跨重启 1167 真机记录（`admin_service.log:2484-2491`）为独立 PowerShell 命令验证 `Enable-PnpDevice` 成功（4.3 s，Status Error→OK），并非产品生成的 `toggle_ps_body`/`restart_ps_body` 脚本体；**产品回退脚本的成功路径仅由单测/集成测试与脚本审查覆盖**。按 lead 决定：如实写入「未覆盖项/边界」，保留 MINOR-1，不再要求补测/改产品。
- **MINOR-2（已解决/关闭）首轮 e2e minor1 18/22 为用户真实开机自启计划任务干扰**：首轮（01:58:48–02:04:54）mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20 全绿，仅 `minor1` 18/22：4 项 FAIL（`m1b_foreign_no_task_created`、`m1_foreign_no_task_created`、`m1_toggle_off_task_removed`、`m1_cleanup_clean`）。根因：用户真实开机自启计划任务 `\DroidExtend`（`D:\DroidExtend\DroidExtend.exe gui --minimized --stream`，RunLevel HighestAvailable）非管理员删不掉（`minor1.json` 的 `scheduler_probe`：`ERROR: Access is denied.`），导致所有「任务不存在」断言失败；产品在非提权下按设计回退写 `HKCU\…\Run` 并清掉自身 Run 键，阶段 15 同套 e2e 为 163/163、gui.rs autostart 逻辑未改，属环境干扰而非 3.2.2 代码缺陷。**处置（lead 经 admin_service）**：导出任务 XML 至 `D:\probe_test\stage16\DroidExtend-task-backup.xml`（02:08:17）→ `schtasks /Delete /TN DroidExtend /F` rc=0（02:08:17）→ 旧 minor1 改名 `minor1-run1-contaminated`，`summary-all-162of163.json` 备份 → 02:08:57–02:09:20 重跑 minor1（`run_minor1.py`，`e2e-minor1-rerun.log`）**22/22** → 合并 `summary.json` 为 **163/163**（含 note：minor1 rerun after temporarily removing the user autostart task, environment cleanup, no product change）→ `schtasks /Create /TN DroidExtend /XML … /F` rc=0 并确认（`admin_service.log:2546-2549`）。**verifier 独立复核**：`minor1/minor1.json` 22/22、`minor1-run1-contaminated/minor1.json` 18/22、合并 `summary.json` 逐 phase 计数合计 **163/163**、`exe_sha256=50723fe4…`。**关闭**。

### OBS

- **OBS-1** `restart_device_impl`（`vdd.rs:1038`）与 `set_enabled_impl`（`vdd.rs:885` 经 `toggle_failure_message`）在 PowerShell 回退失败后，把已组合的「pnputil 失败（…）；PowerShell 回退也失败（…）」文本再次送入 `pnputil_failure_message` → `clean_pnputil_output`。当前幂等、消息完整（失败退出码为 PS 的 5/1，不会命中 1223/4 分支）；但属脆弱耦合，若未来该文本某行恰为 PnP 标题行会被吞掉。建议未来在已知来自回退时直接沿用 `text`。
- **OBS-2** `run_ps_body` 对 stdout+stderr 合并字节做「合法 UTF-8 否则 OEM」整体判定；若同时出现 UTF-8 输出与 OEM 本地化报错（混合编码），整体回退 OEM 会令 UTF-8 中文部分乱码。正常失败行均为 ASCII（实例 ID + `OK/Error` + 英文/本地化异常消息），实际影响极低；可作为后续加固点（stdout/stderr 分开解码）。
- **OBS-3** `run_ps_body` 的 `-ExecutionPolicy Bypass` 对 `-Command` 内联脚本非必需（无害）；`-WindowStyle Hidden` 与 `CREATE_NO_WINDOW` 双保险，无窗口。
- **OBS-4** 超时上界：单节点最坏 `PNPUTIL_TIMEOUT 20s + PS_TOGGLE_TIMEOUT 30s`（重启 40s），多节点线性累加；pnputil 超时按退出码 1 处理并触发回退。通常只有 1 个 owned 节点，且本轮真机 `pnputil` 直通，未触及超时。
- **OBS-5** 找不到 PowerShell 时无「改用 PowerShell」日志行（仅错误文本含「（找不到 PowerShell，无法回退重试）」）；`fallback_without_powershell_reports_the_pnputil_error_and_the_missing_retry` 单测断言 `logs.is_empty()`，行为一致。
- **OBS-6** `manual_zh.txt`/`manual_en.txt` 采用 CRLF（309/408 处）、无 BOM、无行尾空白、末尾换行；其余阶段 16 文档（报告/ADR/README/notes/changelog）均为 UTF-8 无 BOM + LF + 无行尾空白 + 末尾换行（抽查 15 个文件，全部通过）。manual 既有 CRLF 风格未被本次改动破坏。
- **OBS-7** `stability` 未重跑 40 分钟（用户要求缩短测试；3.1.0 曾提前 21 分钟结束）——沿用 STAGE16_FACTS 记录，报告保留该边界，不额外宣称。
- **OBS-8** 占位符：02:29 复查，阶段 16 中英文报告与 `dist/notes-3.2.2.release.md` 的模板占位符已清零（README×4 亦为 0）；`ADR.md`/`ADR.en.md`/`开发日志.md`/`CHANGELOG.en.md` 仍含发布后回填类占位符（`BACKFILL`/`E2E_FINAL`/`SETUP_HASH`/`SETUP_SIZE`/`UPGRADE_TEST`/`VERIFIER`），其中验证类值已确定（Setup 28,338,063 B `0b337d7b…57697`、e2e 163/163、升级 20/20、verifier 带条件 PASS），仅 `BACKFILL` 与发布事实待发布后回填。本报告不含自身/ZIP/发布事实/回填提交哈希。

## 5 独立复跑结果

| 命令（cwd `D:\dsh projects\droid-extend\rust`） | 结果 |
| --- | --- |
| `cargo test --offline -p dx-display` | exit 0；unit tests **79 passed / 0 failed / 0 ignored**（4.93 s）；doc-tests 0 passed；包含新增 7 个 vdd 单测 + 1 个 win32 GBK 单测 + 既有 vdd/win32/xml/selfheal 测试 |
| `cargo clippy --offline -p dx-display --all-targets` | exit 0（2.11 s，无 warning） |

未执行（按要求或由 lead 负责）：workspace 全套 `cargo test` / `cargo xtask check`（避免卡住）、fmt、`verify-version` 独立复跑（已核对 lead 日志）、任何 exe/APK/Setup 构建、e2e、安装器升级、重启机器/手机。

## 6 对 lead 证据的核对

### 6.1 闸门日志（`D:\probe_test\stage16\gates\`）

- `summary.txt`：fmt exit=0；clippy exit=0；tests exit=0 suites=39 passed=1473 failed=0 ignored=4；verify-version exit=0；tests-en exit=0 suites=39 passed=1473 failed=0 ignored=4。
- 独立计数复核 `tests.log` 与 `tests-en.log`：各 `39 suites / 1473 passed / 0 failed / 4 ignored`，且无 `test result: FAILED`。
- `clippy.log`：`Checking dx-display/dx-device/dx-update/dx-session/dx-shell/dx-app v3.2.2` → `Finished dev profile`，exit=0；`verify-version.log`：`version check: PASS (3.2.2, versionCode 82, 24 literals checked)`；`fmt.log` exit=0。

### 6.2 产物哈希（verifier 实测）

| 产物 | 大小 (B) | SHA256 | 与 lead 提供值 |
| --- | --- | --- | --- |
| `dist/dx-app-3.2.2.exe` | 5,573,632 | `50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649` | 一致 |
| `dist/DroidExtend.apk` | 157,987 | `4f679f7bb6b2f418d043636079bb4e5f244eaebb8cc7f451da2735fa2de26d99` | 一致 |
| `dist/DroidExtend-Setup-3.2.2.exe` | 28,338,063 | `0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697` | 一致（mtime 2026-12-21 02:17:28 冻结） |
| `dist/notes-3.2.2.release.md` | 21,671 | `79930d26aa408365154f2c5af76061c8e57684f903ff590b5a360c01e23fae4a` | 一致 |
| ZIP / 报告快照 / 发布事实 | — | **待 lead 发布后回填**（本报告不写这些哈希） | — |

### 6.3 提权扩展屏真机探针与跨重启 1167 记录

- `extend/result.json` 与 `extend/probe.log`：**21/21 PASS**，`started_at 2026-12-21 01:57:37`、`finished_at 01:58:10`，`exe_sha256 50723fe4…`；流程可复核：`pre_node_disabled`（ROOT\DISPLAY\0001 problem 22 / Error）→ 启动提权 GUI `--stream` → `node_auto_reenabled`（`fallback_used=False`）→ `stream_started_extend` +6.51 s → `phone_first_frame_rendered`/`native_capture_started` +10.02 s → `host_stats_seen` +18.53 s → `vdd_enabled_in_stream` / `extend_display_attached`（monitors 2 / ours 1 / problem 0 / OK）→ `phone_screenshot_saved` 4,058,426 B → `no_visible_console_windows []` / `no_shell_child_processes []`（audit 134 samples，seen `DroidExtend.exe` 1820 + `DroidCapture.exe` 10900）→ `graceful_exit rc=0 1.0s` → `deep_disabled_node_logged` / `node_disabled_after_deep_quit`（problem 22）→ `cleanup_node_reenabled`（cleanup `Enable-PnpDevice rc=0 out=OK`）。
- 跨重启 1167 真机记录：`D:\probe_test\admin_service.log:2484-2491`（2026-12-21 01:18:30 `pnputil.exe /enable-device ROOT\DISPLAY\0001` → `rc=1167`；01:18:49 PowerShell `Enable-PnpDevice …` → 01:18:53 `rc=0`；01:18:53 复查 `pnputil /enum-devices` → rc=0）。注：该条为独立命令验证，非产品回退脚本本体（见 MINOR-1）。

### 6.4 全量镜像 e2e — PASS 163/163

- 最终 `D:\probe_test\stage11-e2e\evidence\real-full\summary.json`：`exe_sha256=50723fe4…`；verifier 独立重算各 phase checks：mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22，**合计 163/163**；`note` 记录 minor1 为 02:08 临时移除用户自启任务后重跑（环境清理，无产品改动）。
- 时间线：首轮 01:58:48–02:04:54（`e2e-final.log`，minor1 首轮 18/22 保存为 `minor1-run1-contaminated/`，`summary-all-162of163.json` 备份）；重跑 02:08:57–02:09:20（`e2e-minor1-rerun.log`，22/22）；APK 版本在日志中确认为 `versionCode=82 … versionName=3.2.2`、设备 `d1de99c4`。
- 任务恢复：`admin_service.log:2546-2549` 显示 02:09:34 `schtasks /Create /TN DroidExtend /XML DroidExtend-task-backup.xml /F` rc=0 且随后的 `/Query` rc=0。**注记（verifier 02:21/02:29 只读复查）**：02:15:48/02:17:58/02:18:03 的 Setup 安装（含最终 3.2.2 Setup）会按 `tools/installer/DroidExtend.iss:445-467` 的 `RemoveAutostartEntries` 在 `ssPostInstall` 删除用户自启计划任务（阶段 15 起即有设计：旧自启项指向无 `gui` 参数的 exe，安装后清除，由首次正常启动按 `settings.json` 重建）；当前机器 `schtasks /Query /TN DroidExtend` 返回「系统找不到指定的文件」，HKCU Run 亦无 `DroidExtend`；而 `D:\DroidExtend\settings.json` 为 `autostart=true`、`auto_extra="--minimized --stream"`，升级冒烟使用 `--data-dir smoke-data` 未走正式数据目录，故未重建。若发布前希望用户机立即保有开机自启项，lead 可用管理员从备份 XML 再次恢复或正常启动一次 `D:\DroidExtend\DroidExtend.exe`（产品按设置重建 `gui --minimized --stream` 任务）；此为安装器既有行为，非 3.2.2 缺陷，不计入 OBS 计数，供 lead 发布前知悉。

### 6.5 最终 Setup — PASS（冻结）

- `dist/DroidExtend-Setup-3.2.2.exe`：28,338,063 B，SHA256 `0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697`，2026-12-21 02:17:28 冻结（内嵌 02:17 定稿 README）；冻结前预演 20/20，最终 Setup 复跑 20/20（`D:\probe_test\stage16\build_setup_provisional.log`、`build_setup_final.log`）。`tools/installer/DroidExtend.iss` 相对 3.2.1 仅 `AppVer` 变化（diff 已核对：+1/−1 行）。verifier 未重建、未执行安装器写入。

### 6.6 3.2.1→3.2.2 安装器真机升级 — PASS 20/20

- 证据：`D:\probe_test\stage16\upgrade\result.json`（offline 读取：`ok=true`，checks 20/20，`duration_s=6.02`，`setup={path, size:28338063, sha256:0b337d7b…}`）、`probe-upgrade.log`、`setup-install.log`、`smoke-data\DroidExtend.log`；时间 02:18:08–02:18:14（最终 Setup，经 admin_service `/SILENT /NORESTART` 覆盖 `D:\DroidExtend`）。
- pre：3.2.1 exe `8789a59d3da8eb8241907a6133ac83aa51660f146a91d310ee5b556520a3c407` 5,522,944 B、icons 1、lnk args `gui`、无 DroidExtend 进程；Setup rc=0 用时 2.70 s（`probe-upgrade.log`: admin_call ms=2704, elapsed 2.71 s；发行过程约 2.7–3.2 s）。
- post：注册表 `3.2.2|D:\DroidExtend\|D:\DroidExtend|desktopicon|`（DisplayVersion 3.2.2、InstallLocation/App Path 仍 `D:\DroidExtend`、Selected Tasks desktopicon、Deselected 空）；lnk args 仍 `gui`；exe `50723fe4…` 5,573,632 B、`--version` = `DroidExtend 3.2.2 (stage 7: gui-app-integration)`、icons 1；安装的 APK 哈希 `4f679f7b…26d99`；`new_dirs={}` 无新顶层目录。
- 冒烟（非提权、`--data-dir` 测试数据目录、mirror/60/close_action=quit/auto_stream=false）：窗口 0.20 s 出现（hwnd 2492374）、日志含 `DroidExtend v3.2.2` 启动、WM_CLOSE 后 1.78 s 退出 0、日志含「收尾完成，退出。」。`D:\DroidExtend` 现为 3.2.2（最终 Setup 安装）。
- 注：升级安装后用户自启计划任务被安装器 `RemoveAutostartEntries` 清除（见 §6.4 注记），属安装器既有设计，非升级测试失败项。

### 6.7 稳定性 — 未重跑（如实记录）

- 40 分钟稳定性本轮未重跑（用户要求缩短测试）；沿用 STAGE16_FACTS 的记录，不在本报告重复宣称。

### 6.8 文档卫生与占位符扫描

- 抽查 15 个文件（阶段 16 中英文报告、ADR 中英、开发日志、CHANGELOG.en、README×4、notes、changelog/manual×4）：全部 UTF-8 可解码、无 BOM、无行尾空白、末尾换行；除 manual_zh/en 既有 CRLF 外均为 LF。
- 02:29 复查占位符：阶段 16 中英文报告、`dist/notes-3.2.2.release.md`、README×4 均已清零；`ADR.md`/`ADR.en.md`/`开发日志.md`/`CHANGELOG.en.md` 仍余发布后回填类占位符（见 OBS-8），其中 `BACKFILL` 与发布事实属发布后回填，其余值已由最终事实确定。

## 7 证据边界与未覆盖项

1. **MINOR-1**：产品自带 PowerShell 回退脚本的**成功路径**本轮真机未触发——同一次开机内 pnputil 直接成功（extend 探针 `fallback_used=False`）；跨重启 1167 真机验证为 `pnputil` 1167 + 独立 PowerShell `Enable-PnpDevice` 恢复；产品回退脚本成功路径仅由单测/集成测试与脚本审查覆盖。按 lead 决定保留为边界，不要求补测。
2. verifier 未跑 workspace 全套测试/`cargo xtask check`/fmt/verify-version（以 lead 闸门日志 + 独立计数复核替代）；未跑 e2e、安装器升级（以 lead 证据 + 独立重算 checks/哈希复核）；未重启机器/手机。
3. 稳定性 40 分钟未重跑（OBS-7）。
4. ZIP、报告快照、发布事实、CI 结果尚未产生，相关哈希与回填提交由 lead 在发布后写入 release-record 与 docs；本报告不写自身/ZIP/发布事实/回填提交哈希。
5. 安装器在 `ssPostInstall` 清除用户自启计划任务属阶段 15 起的既有设计；最终 Setup 安装后当前机器 `\DroidExtend` 任务不存在（§6.4 注记），不在本阶段代码改动范围内，已告知 lead。

## 8 建议

1. 发布前可选：如希望用户机立即恢复开机自启项，lead 以管理员从 `D:\probe_test\stage16\DroidExtend-task-backup.xml` 再次 `schtasks /Create /TN DroidExtend /XML … /F`，或正常启动一次 `D:\DroidExtend\DroidExtend.exe` 让产品按 `settings.json`（autostart=true，auto_extra="--minimized --stream"）重建。
2. 阶段 16 报告「未覆盖项」保留 MINOR-1 的说明；MINOR-2 已按复跑 22/22 与合并 163/163 的事实写为已解决，报告中保留首轮 18/22 的环境原因经过。
3. 发布后由 lead 回填：ADR/开发日志/CHANGELOG.en 的 `BACKFILL` 与发布事实类占位符、release-record、ZIP 与报告快照哈希；`dist/` 快照保持发布时点。
4. 非阻塞改进（可留待后续阶段）：`run_ps_body` 分 stdout/stderr 解码；回退失败文本避免再次经 `pnputil_failure_message` 清洗；`gui.rs` 删除计划任务时检查退出码并在失败时提示。

## 9 定稿检查清单

- [x] 代码审查（16 文件 diff、vdd/win32/display/gui/assets/ISS/版本 bump）、独立复跑 dx-display 79 passed 与 clippy exit 0。
- [x] 闸门日志、探针 21/21、1167 真机记录、产物 exe/APK/Setup/notes 哈希核对。
- [x] e2e 163/163 复核（minor1 重跑 22/22、合并 summary、exe 50723fe4）；MINOR-2 已解决。
- [x] 最终 Setup 冻结核对（28,338,063 B `0b337d7b…57697`，02:17:28）与 3.2.1→3.2.2 升级 20/20 核对（`D:\DroidExtend` 现为 3.2.2）。
- [x] 阶段 16 中英文报告与 notes 占位符清零复查；本报告不含自身/ZIP/发布事实/回填提交哈希。
- [x] 本报告 v1.1 写入 `docs/evidence/stage16/verifier-report.md` 与 `D:\probe_test\stage16\verifier-report.md`（两处同内容）。
- [ ] 发布后由 lead 回填：发布事实、ZIP、报告快照哈希、CI、回填提交（release-record 与 docs）；ADR/开发日志/CHANGELOG.en 的发布后占位符清零。
- [ ] 发布前可选：lead 决定是否恢复用户机 `\DroidExtend` 自启任务（§6.4 注记）。

## 10 English Summary

**Stage 16 (v3.2.2) independent verification — final v1.1 (2026-12-21 02:30). Verdict: Conditional PASS.** BLOCKER 0, MAJOR 0, MINOR 2, OBS 8, NIT 0. Scope: read-only review of the 16 uncommitted files on `rust-rewrite` (HEAD `d6c173e`, +635/−66): `rust/dx-display/src/vdd.rs`, `win32.rs`, `display.rs`, `rust/dx-app/src/cli/gui.rs`, 4 assets, `tools/installer/DroidExtend.iss`, version bump to 3.2.2 / versionCode 82, and independent reruns.

**What the fix does (m75339: summary first):** when pnputil fails to enable/disable/restart the owned VDD node (e.g. exit 1167 for a node disabled before reboot), vdd.rs retries once through hidden PowerShell (`Enable-PnpDevice` / `Disable-PnpDevice -Confirm:$false`, per instance ID, Status checked) except for 1223/4; pnputil output is decoded with the OEM code page (`GetOEMCP` + `MultiByteToWideChar`) and stripped of the PnP banner; GUI logs join all non-empty error lines (`message_summary`) and `extend_inner` appends the `ensure_on` failure detail instead of only 'device node exists but screen is not active'.

**Verified independently:** `cargo test --offline -p dx-display` → 79 passed / 0 failed (incl. 7 new vdd + 1 GBK win32 tests); `cargo clippy --offline -p dx-display --all-targets` → exit 0. Gate logs: 39 suites / 1473 passed / 0 failed / 4 ignored (zh+en), fmt/clippy exit 0, verify-version PASS (3.2.2, versionCode 82, 24 literals). Artifacts: exe 5,573,632 B `50723fe4…37649`; APK 157,987 B `4f679f7b…26d99`; final Setup 28,338,063 B `0b337d7b…57697` (frozen 02:17:28, rehearsal and final 20/20); notes 21,671 B `79930d26…fae4a`. Elevated extend probe 21/21 (`fallback_used=False`); real-machine 1167 record (`admin_service.log:2484-2491`: pnputil rc=1167 at 01:18:30 → standalone PowerShell `Enable-PnpDevice` rc=0 at 01:18:53). Full mirror e2e: **163/163** (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22 after rerun; merged `summary.json` with note, exe 50723fe4). 3.2.1→3.2.2 silent upgrade: **20/20** (Setup rc=0 in 2.70 s; registry 3.2.2; InstallLocation/App Path unchanged `D:\DroidExtend`; desktop lnk args `gui`; exe `50723fe4…`; `--version` 3.2.2; icons 1; installed APK `4f679f7b…`; no new top-level dir; non-elevated smoke window 0.20 s, exit 0 in 1.78 s, log has v3.2.2 start and clean shutdown). PowerShell fallback safety: single-quote escaping (`''`), no double quotes, hidden via `CREATE_NO_WINDOW` + `-WindowStyle Hidden`, owned nodes only (hardware-id filter), timeouts 20 s pnputil / 30 s toggle / 40 s restart, both-side details kept on double failure.

**MINOR-1 (boundary, no further testing required):** the product-generated fallback script's success path was not exercised on real hardware this round (probe used pnputil directly; the 1167 real-machine check was a standalone PowerShell command); the product fallback success path is covered only by unit/integration tests and script review. **MINOR-2 (resolved/closed):** the first e2e run had minor1 18/22 because the user's real autostart scheduled task `\DroidExtend` (`D:\DroidExtend\DroidExtend.exe gui --minimized --stream`, HighestAvailable) could not be deleted non-elevated (`scheduler_probe: ERROR: Access is denied.`); lead backed up the task XML (`DroidExtend-task-backup.xml`), deleted the task via admin_service, renamed the old run `minor1-run1-contaminated` (backup `summary-all-162of163.json`), reran minor1 22/22 (02:08:57–02:09:20, `run_minor1.py`, `e2e-minor1-rerun.log`), merged to 163/163, and restored the task via `schtasks /Create /XML` (admin_service.log:2546-2549). Note (verifier read-only check at 02:21/02:29): the Setup runs at 02:15–02:18 (including the final 3.2.2 Setup) delete autostart entries post-install by design (`tools/installer/DroidExtend.iss:445-467`, unchanged since stage 15), so `\DroidExtend` is currently absent; `D:\DroidExtend\settings.json` has `autostart=true` and `auto_extra="--minimized --stream"`, so a normal launch of the installed app (or restoring from the backup XML) recreates it — flagged for lead's awareness, not a 3.2.2 defect. **Remaining condition:** release-time backfill only (ZIP, report snapshot hashes, release facts, CI, backfill commit, and the release-time placeholders in ADR/CHANGELOG/开发日志); this report intentionally contains no hash of itself, the ZIP, release facts, or the backfill commit.
