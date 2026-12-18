# 阶段 7 独立验证报告（stage6-verifier → 阶段 7 GUI 与应用集成）

- 验证时间：2026-12-19 05:19–05:30 (+08)
- 验证对象：worktree `D:/probe_test/droid-extend-s7merge`（分支 `stage7-merge`，HEAD `d6e7d25b8c95b485342b88d67605539495959144`，未提交阶段 7 改动）
- 对照基线：`D:/probe_test/droid-extend-s7rs`（s7rs 工作树）与 HEAD `d6e7d25`
- 冻结真窗候选：`D:/probe_test/stage7/dx-app-gui/dx-app.exe`，8,319,488 B，mtime 2026-12-19 04:57:29，SHA-256 `86F667134504E79D0258CB495F0594A70B176E6A0558F6160C1C4300E4BBB56C`（独立复核一致）；`--version` 输出 `DroidExtend 3.0.0-beta.6 (stage 7: gui-app-integration)`（版本号仍为 beta.6，bump 属发布步骤）；`--version --json` 返回 stage=7、stage_name=gui-app-integration；`gui --help` 正常列出 `--minimized/--stream/--data-dir/--config/--help`。
- 环境：Windows（PowerShell 5.1）、cargo 1.100.1、Python 3.14.7；门禁在 `rust/` 下运行，TEMP/TMP 指向 `rust/target/tmp/verify`，离线模式，日志保存在工作树外 `D:/probe_test/stage7-verify-tmp/`；本验证只写入了本报告一个文件，未改代码/文档、未提交。
- 方法：只读代码审查、独立复跑门禁与 Python 测试、s7rs↔s7merge 文件级比对与 rustfmt 等价性验证、report.json 冻结哈希核对、截图目视抽查、关键代码路径 grep、冻结 exe CLI 核对、并发出现的发布文档抽查。

## 1. 合并保真

### 1.1 阶段 7 文件与 s7rs 对照
比对范围：`rust/dx-shell/**`（Cargo.toml、src 10 文件、examples/shell_smoke.rs）、`rust/dx-app/src/cli/gui.rs`、`rust/dx-app/assets/**`、`rust/dx-app/tests/stage7_cli.rs`、`tests/test_webui_stage7.py`、`host/webui/web/{index.html,app.js,style.css}` 等 26 个文件：**同字节 17 个、差异 9 个、缺失 0 个**。

9 个差异文件全部位于 `rust/dx-shell`：`src/lib.rs`、`src/bridge.rs`、`src/close.rs`、`src/assets.rs`、`src/gui.rs`、`src/single.rs`、`src/tray.rs`、`src/winhook.rs`、`examples/shell_smoke.rs`。逐文件 diff 显示为 rustfmt 换行/缩进/尾逗号格式化，无逻辑改动；独立证据：
- 在 s7rs 只读执行 `cargo fmt --all -- --check` → **exit 1**，报错位置正好覆盖上述 9 个文件（及可能其他 dx-shell 文件）；
- 把 s7rs `rust/dx-shell` 复制到临时目录，用 `rustfmt --edition 2021` 格式化后与 s7merge 同路径文件逐字节比较：**Cargo.toml、src/{lib,bridge,close,assets,gui,single,tray,winhook}.rs、examples/shell_smoke.rs 全部 FMT_EQ=True（哈希完全相同）**。结论：合并仅对 s7rs 未格式化的 dx-shell 源码执行了 rustfmt，**语义零漂移**。

其余 17 个文件（含 `rust/dx-app/src/cli/gui.rs`、`rust/dx-app/assets/**`、`rust/dx-app/tests/stage7_cli.rs`、`tests/test_webui_stage7.py`、`host/webui/web/app.js|index.html|style.css`、`rust/dx-shell/Cargo.toml`、`src/theme.rs`、`src/shim.js`）与 s7rs **逐字节一致**；web 三件套 SHA-256 与 report.json `web_assets` 一致（index `F157C69C…`、app `AC58E7DC…`、style `2AFF5244…`）。

### 1.2 重叠文件与 HEAD（阶段 6 / beta.7）
- `rust/dx-app/src/cli.rs`：仅新增 `pub mod gui;`、usage/help 行与 `gui::dispatch_tokens*` 两处转发（+11 行量级），未删 stage6 的 input 分发；
- `rust/dx-app/src/lib.rs`：仅新增 `#![recursion_limit = "512"]`；
- `rust/dx-core/src/lib.rs`：`STAGE` 6→7、`STAGE_NAME`→`gui-app-integration`、`STAGE_SUMMARY` 换成阶段 7 文案、单测改名 `stage_constants_describe_stage_seven`；
- `rust/dx-core/tests/stage1_contract.rs`：仅两行断言 STAGE=7 / STAGE_NAME；`VERSION` 仍为 `3.0.0-beta.7`、`version.rs` beta.7、`host/version.py` beta.7 未被本次改动；
- `rust/Cargo.lock` 为 dx-shell 新增的 tao/wry 依赖树（+2,615 行）；`rust/dx-shell/Cargo.toml` 新增依赖；未见删除或回退 stage6/beta.7 内容。

### 1.3 report.json 冻结哈希核对（发现 MINOR-1）
- `web_assets` 5/5 匹配 s7merge；
- `dx_shell_sources` **9/12 不匹配 s7merge**（lib.rs、bridge.rs、close.rs、assets.rs、gui.rs、single.rs、tray.rs、winhook.rs、examples/shell_smoke.rs），但 12/12 与 **s7rs 原文件**匹配（如 s7rs gui.rs `dc125e8c…` = report 值；s7merge gui.rs `c533dee1…`）。原因即 §1.1 的 rustfmt：report.json 记录的是冻结 exe 对应 s7rs 构建源码的哈希，合并后的 s7merge 经过格式化字节不同。功能与冻结 exe 真实性不受影响，但该哈希表不能直接当作合并树指纹使用，见 MINOR-1。

## 2. 门禁独立复跑

命令于 05:20:20 启动、05:20:43 完成（耗时 23 s）：
| 门禁 | 结果 | 说明 |
|---|---|---|
| `cargo fmt --all --check` | exit 0 | 无输出（格式干净；s7rs 不干净 → 合并时格式化） |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | exit 0 | Finished dev profile；PowerShell 把 cargo 进度写到 stderr 的 NativeCommandError 为捕获噪声，退出码 0 |
| `cargo test --workspace --all-targets --offline` | exit 0 | **29 个 test result 段，1,243 passed / 0 failed / 0 ignored** |
| `python tests/test_webui_stage7.py` | exit 0 | **Ran 63 tests in 0.292s — OK**（任务说明写 0.412s，仅耗时差异） |

逐 crate/suite（passed）：dx-app lib 111、main 0、stage3_cli 9、stage4_cli 10、stage5_gap03_cli 15、**stage7_cli 23**；dx-core lib 132 + stage1_contract 48；dx-device lib 252 + stage2_contract 74；dx-display lib 66；dx-input lib 35 + loopback 16；dx-media lib 115 + capture_smoke 0；dx-protocol lib 3 + stage3_contract 53 + vectors_clock 18 + vectors_touch 20 + vectors_uplink 8 + vectors_video 9；dx-session lib 80 + server_loopback 17 + session_behavior 6 + stage3_contract 59；**dx-shell lib 45** + shell_smoke example 0；dx-update lib 3；xtask 16。合计 1,243，与 lead 给出的数字完全一致。

## 3. 证据真实性与代码断言核对

### 3.1 文件与时间线
- `docs/evidence/stage7/gui/report.json`：12,675 B，SHA-256 `793139BD245C37165684EF9709EF494CB337F438CBB53EFFF7151DD2365F142C`（与 STAGE7 英文验收报告引用值一致）；`implementation.md`：23,918 B，SHA-256 `491988c7a1bcacc4…`；
- 截图 53 张、合计 4,085,291 B（约 3.9 MiB），mtime 04:23:29–05:04:58，与 report 中 03:06–05:07 的执行时间线一致；冻结 exe 存在且哈希/mtime 与 report 一致；
- report.json 的 197 行 JSON 可解析，W1–W6、S1、B1–B8、limitations、observations、rollback 字段齐全。

### 3.2 截图目视抽查（6 张）
已读取查看：`t1_terms.png`（隐私政策与使用条款模态，含“同意并继续”，版本徽标 v3.0.0-beta.6，原生标题栏）、`t6_cancel.png`（设置→关于页，取消后回到主窗，非询问模态）、`t7d_stream.png` 与 `t7b_streaming.png`（页面“投屏中”，但日志显示 `ffmpeg.exe 未找到` / ddagrab 启动失败、h264_nvenc 重试、指标为 `-`）、`t7m_changelog.png`（关于 DroidExtend 模态第 2 行“版本 v3.0.0-beta.6  (2026-12-19)”）、`t7n_manual_modal.png`（使用说明首行“DroidExtend 使用说明   v3.0.0-beta.6”）。B7 的动态版本文案修复有直接视觉证据；标题栏为强调蓝色，与 limitations 中 ColorPrevalence=1 的说明相符。

**证据问题（MINOR-2）**：
1. report.json 引用了不存在的截图文件：`t4_about.png`、`t7n_manual_page.png`（报告正文实际使用的是 `t7n_manual_modal.png`）；`implementation.md` 提到的 `theme_light.png` 也不在归档中；
2. W4 引用的流式截图 `t7d_stream.png`/`t7b_streaming.png` 内容是 ffmpeg 缺失/ddagrab 失败重试阶段，而非 report 所述最终 x264+gdigrab 成功链路；证据目录未归档原始运行日志/脚本（report.logs 亦无），因此 W4“真机 mirror 全链路 PASS”无法仅凭归档证据独立复核，列为 UNVERIFIED（由 harness 报告声明，不判为造假，但与证据引用不符）。

### 3.3 关键代码断言核对（源码事实）
- **B1 ask 取消复位**：`dx-shell/src/close.rs:177-180` 新增 `on_ask_cancelled()`（仅 Asking 时回 Idle，不能撤销 Quit/Tray），单测 `cancelled_ask_returns_to_idle_and_can_ask_again`（:280）、`cancel_does_not_undo_quit_or_tray`（:295）；`gui.rs:479` 调用 `s.close.on_ask_cancelled()`；`gui.rs:350` 弹窗脚本优先调用 `window.__dxAskHost`（适配 s7fe 前端）；app.js 中存在 `__dxAskHost`/MutationObserver（grep 命中，63 个前端契约测试通过）。
- **B2 几何 inner**：`dx-shell/src/gui.rs:113` `inner_geometry(normal, frame_w, frame_h)`，`:304` save_geometry 使用；单测 `:815-837` 断言 (1250,800) 与过小窗口 None；实现描述与代码一致。
- **B3 50ms 唤醒**：`gui.rs:46` `WAKE_INTERVAL_MS: u64 = 50`；`:547` `EventLoopBuilder::<ShellUserEvent>::with_user_event().build()`；空闲唤醒路径成立。
- **B4 可重入**：`gui.rs:673-702` `pending_close` + `try_borrow_mut` 处理 CloseRequested/Wake，与描述一致。
- **B5 ask 超时**：`close.rs:9` `DEFAULT_ASK_TIMEOUT_MS = 15_000`，`on_ask_timeout`（:142）与单测（:237-238）覆盖；Tray 动作路径存在 `on_tray_chosen`（close.rs 测试 + gui.rs 逻辑）。
- **B6 winhook**：`winhook.rs` 含 `PostQuitMessage` 与 `HOOK_TEST_LOCK` 相关处理（源码存在）。
- **B7 文档版本**：`rust/dx-app/src/cli/gui.rs:64` `APP_DATE = "2026-12-19"`，`:2273` `doc_value` 动态替换 `dx_core::VERSION`；真窗截图已目视确认。
- **GAP-1（阶段 6）关闭核对**：`rust/dx-app/src/cli/gui.rs:2709-2717` 的 `UiEvent::HiddenToTray` 分支调用 `handle.release_input()`，`Ok(true)` 才打日志 `窗口已隐藏到托盘，触控输入已释放。`；`rust/dx-session/src/session.rs:585` `release_input()` 发送 `Command::ReleaseInput`；`:875` 调 `release_touch("控制窗口已关闭")` 并回传结果；`rust/dx-input/src/server.rs:553-570` `Command::Release` 调 `processor.release(...)` 并把返回值作为 `reply`（`pub fn release` 在 :989，与文档引用 :988-999 一致）。**结论：隐藏到托盘确实调用了释放链路；无按压时返回 false 无日志属语义正确，GAP-1 可按 OBS-1 关闭**（建议未来无条件记一行状态，非阻塞）。
- **5 个 Unimplemented**：`rust/dx-app/src/cli/gui.rs:2469-2473` 恰为 `Linkspeed`、`CursorCheck`、`InstallUsbDriver`、`CheckUpdate`、`InstallUpdate` 返回 `ActReply::Unimplemented(...)`；其余 23 act 由 HostBackend 实现（`bridge.rs` `ACT_NAMES` 28 项、`SET_FIELD_NAMES` 29 项与旧 `bridge.py` 名称一致，63 个前端测试覆盖 act/字段契约）。
- **opt-in 边界**：`host/webui/main.py`、`core.py`、`bridge.py` 在 `git status` 中无改动（默认 pywebview 宿主保持）；改动仅 `host/webui/web/*`；`dx-app/Cargo.toml` 只增加 `dx-shell = { path = "../dx-shell" }`；`dx-app gui` 为独立子命令入口（`cli.rs` 新增转发），默认行为不变。
- **桥接/状态机**：`bridge.rs` 的 28 act/29 字段/信封/错误码、`shim.js`、`assets.rs` 五资源查找、`single.rs` 互斥体、`tray.rs` Shell_NotifyIconW、`winhook.rs` 会话消息映射均在源码中可见；因本验证不启动 GUI，真实窗口交互行为依赖 report/截图与源码审查（见 UNVERIFIED）。

## 4. 文档一致性抽查与并发状态

验证期间（05:19–05:23）工作树出现并发文档改动：新增 `docs/STAGE7_GUI_APP_INTEGRATION.en.md`（46,193 B，SHA-256 `54aac19284d95488…`），修改 `CHANGELOG.en.md`（§68/§69，SHA-256 `c0844813…`）、`开发日志.md`（§68/§69，`cb65edfe…`）、`README*.md`、`docs/ADR*.md`；`docs/evidence/stage7/` 部分文件被 `git add` 暂存（`A`）。本报告基于 05:23 的树状态；未改动这些文件。

- 事实一致：STAGE7 英文报告与 CHANGELOG/开发日志中的测试数字（29 段 / 1,243 passed / 63 Python tests）、冻结 exe 大小/哈希/mtime、report.json 哈希 `793139BD…`、53 张截图、GAP-1 关闭描述、opt-in 边界均与本次独立核对一致；发布事实部分保留 `[[RELEASE_FACTS]]` 占位与“待发布后回填”，未发现编造的 commit/tag/资产哈希；
- **MINOR-3（行数陈旧/口径不一）**：`implementation.md` 第 1 节表格写 dx-shell `gui.rs 607`、`bridge.rs 761`、`tray.rs 362`、`winhook.rs 280`、`close.rs 229`、`single.rs 123`；实际合并树物理行数为 gui.rs 839、bridge.rs 964、tray.rs 457、winhook.rs 350、close.rs 318、single.rs 145（API 未变，属记录未随增量更新）。CHANGELOG.en.md §68.2 与开发日志 §68.2 仍写“gui.rs 607 行原版后增至 694”，与合并树 839 行不符；同一节写 dx-app `gui.rs` 2,883 行，物理行数按 Python splitlines 为 3,015（PowerShell Measure-Object -Line 为 2,883，疑似空行口径差异）；STAGE7 英文报告表中“合并树行数”应按同一口径统一；
- **OBS-2（先写结论/引用未落盘文件）**：STAGE7 英文验收报告在 verifier 报告尚未产出时已写明“Verdict: PASS within the Stage 7 frozen boundary … no open BLOCKER/MAJOR”，并引用 `docs/阶段7-GUI与应用集成.md`（05:23 尚不存在）；CHANGELOG/开发日志 §69 引用 `docs/evidence/stage7/gates/` 与 `release/`（目录存在但为空）；本报告结论与之一致，但建议验收报告改为引用 verifier 报告或在发布前补齐对应文件；
- **OBS-3（截图命名/内容）**：`t6_cancel.png` 内容为设置→关于页（取消后的恢复态），非 askClose 询问框本身；`t7m_changelog.png` 内容为“关于 DroidExtend”模态（非更新日志），文件名与内容语义不一致，属证据可读性问题；
- **OBS-4（发布文案）**：§69.1 称阶段 7 代码/证据已合并 `stage7-merge` 并准备自动发布 beta.8，但当前阶段 7 改动尚未 commit（HEAD 仍 d6e7d25），文档中“已合并（worktree）”表述与“尚未提交”并存，宜在提交/发布后回填最终提交与资产事实（当前占位符方式可接受）；
- 未完成/未核对：中文验收报告 `docs/阶段7-GUI与应用集成.md` 在验证时未出现；CHANGELOG §69.2 提到的“dx-app gui 触摸认证硬编码 compat”未在本次 05:33 时限内独立复核，记为未核对；其余文档（README/ADR 改动）未逐行审阅。

## 5. 问题清单

| 级别 | 编号 | 描述 | 证据 | 建议 |
|---|---|---|---|---|
| BLOCKER | — | 无 | 全部门禁通过；合并差异为纯格式化；冻结 exe 哈希一致 | — |
| MAJOR | — | 无 | — | — |
| MINOR | MINOR-1 | report.json `frozen_artifacts.dx_shell_sources` 9/12 与合并树不匹配（对应 s7rs 原字节） | FROZEN_MISMATCH 9 项；s7rs fmt check exit 1；临时 rustfmt 后 FMT_EQ 全 True | 在验收/发布文档注明哈希为 s7rs 冻结源码指纹，或补一份合并后（rustfmt 后）的 dx-shell 哈希清单 |
| MINOR | MINOR-2 | 证据引用缺失/不匹配：report 引用 `t4_about.png`、`t7n_manual_page.png` 不存在；W4 引用截图显示 ffmpeg 缺失/ddagrab 重试而非最终成功，原始日志未归档 | report.json 行 77/106；截图目视；mtime 目录清点 53 张 | 修正截图引用；补充最终成功态截图与原始日志/脚本；否则将 W4 结论标为依赖 harness 报告 |
| MINOR | MINOR-3 | 文档行数陈旧/口径不一致（dx-shell 多文件、dx-app gui.rs） | implementation.md §1；CHANGELOG/开发日志 §68.2；实测行数 | 统一按物理行更新文档或删除行数罗列 |
| OBS | OBS-1 | `t6_cancel.png`、`t7m_changelog.png` 文件名与截图内容语义不一致 | 目视截图 | 重命名或在图注说明 |
| OBS | OBS-2 | 英文验收报告在 verifier 报告前预写 PASS；引用中文报告（当时未落盘）与空 gates/release 目录 | 05:23 文件清单/目录内容 | 引用本报告并补齐/清理空目录引用 |
| OBS | OBS-3 | GAP-1 已按源码核对关闭（隐藏托盘确实调用 release_input，仅持有按压时记日志） | gui.rs:2709-2717、session.rs:585/875、server.rs:553-570/989 | 保留 OBS-1 建议（未来无条件记状态行） |
| OBS | OBS-4 | 并发文档改动与暂存状态在验证期间变化；阶段 7 改动尚未提交 | git status 05:19 vs 05:23 | 提交前重新确认工作树与文档占位符 |
| GAP | GAP-1 | 归档证据目录不含原始真窗/真机日志、脚本与 gates/release 产物；verifier 未独立启动 GUI 重放 | docs/evidence/stage7 仅 report/implementation/53 图 | 发布前归档原始日志/脚本或明确引用外部路径 |
| UNVERIFIED | UNVERIFIED-1 | 真机 mirror 全链路 W4 的最终成功态、extend/VDD、真实系统关机、DWM 暗色标题栏视觉、托盘鼠标菜单、多屏/多 DPI、无 WebView2 Runtime 降级、release 构建、autostart 真窗点选 | report.limitations 与本次审查范围 | 与阶段 7 限制一致，非阻塞；真机/扩展模式按后续阶段计划复验 |
| UNVERIFIED | UNVERIFIED-2 | 旧 pywebview 默认宿主与 s7fe 前端的真实运行回归（仅由 63 个静态前端测试与 bridge.py 未改动间接覆盖） | 未启动 Python GUI | 如 beta.8 默认仍走旧宿主，建议发布前至少运行旧宿主冒烟 |

## 6. 结论

**PASS（限阶段 7 冻结边界，合并工作树 `stage7-merge`，冻结 debug 候选 `86F66713…`）**。
理由：合并保真成立（9 个差异全部可用 rustfmt 复现为逐字节相同，无语义改动；重叠文件仅追加 stage7 入口且 stage6/beta.7 内容保留）；独立复跑 fmt/clippy/`cargo test --workspace --all-targets --offline`（29 段 1,243 passed/0 failed/0 ignored）与 `tests/test_webui_stage7.py`（63 OK）全部通过；冻结 exe 存在、哈希/mtime/版本及 CLI 行为一致；report.json/implementation.md 的核心断言（B1–B7、5 个 Unimplemented、opt-in、GAP-1 释放链路）在源码中有对应实现；截图提供了条款/主界面/关于与使用说明动态版本行的直接证据。
未发现 BLOCKER/MAJOR。遗留 3 个 MINOR（冻结哈希表与合并树不一致、证据截图引用/内容缺口、文档行数陈旧）与 OBS/GAP/UNVERIFIED，属于证据与文档收尾问题，不影响阶段 7 功能验收；建议发布前修正 MINOR-2 的引用并补齐归档，其余可按非阻塞记录。

## English Summary

**Verdict: PASS within the Stage 7 frozen boundary** (merge worktree `D:/probe_test/droid-extend-s7merge`, branch `stage7-merge`, HEAD d6e7d25; frozen debug candidate 8,319,488 B, mtime 2026-12-19 04:57:29, SHA-256 `86F667134504E79D0258CB495F0594A70B176E6A0558F6160C1C4300E4BBB56C`, reporting version `3.0.0-beta.6` with stage 7 `gui-app-integration`). Independent gates all passed: `cargo fmt --all --check` exit 0, clippy `-D warnings` exit 0, `cargo test --workspace --all-targets --offline` exit 0 with 29 test-result groups and **1,243 passed / 0 failed / 0 ignored**, and `tests/test_webui_stage7.py` **63 tests OK**. Merge fidelity: of 26 stage-7 files compared with the s7rs baseline, 17 are byte-identical and 9 (all `rust/dx-shell` sources plus `examples/shell_smoke.rs`) differ only by rustfmt; applying `rustfmt --edition 2021` to a copy of the s7rs tree makes all 10 files byte-identical (s7rs `cargo fmt --check` fails on those files). Overlapping files only add the `gui` module/dispatch, `recursion_limit=512`, and stage-7 constants; Stage 6/beta.7 content is preserved. No BLOCKER/MAJOR found. Three MINORs: (1) report.json `frozen_artifacts.dx_shell_sources` matches the pre-rustfmt s7rs bytes (9/12 hashes differ from the merged tree, though semantics are identical); (2) report.json references missing screenshots (`t4_about.png`, `t7n_manual_page.png`), and the cited W4 streaming screenshots show ffmpeg-missing/ddagrab retry states rather than the final x264+gdigrab success, with no raw logs archived (W4 success therefore UNVERIFIED independently); (3) stale line counts in implementation.md/CHANGELOG/开发日志 (dx-shell gui.rs 607/694 vs 839 physical lines, bridge/tray/winhook/close/single similarly; dx-app gui.rs 2,883 vs 3,015 physical lines). Code assertions verified in source: B1 `on_ask_cancelled`, B2 `inner_geometry` + unit test, B3 50 ms wake thread, B4 `try_borrow_mut`/`pending_close`, B5 ask timeout, B7 dynamic `doc_value` version/date (also confirmed in screenshots `t7m_changelog.png` and `t7n_manual_modal.png`), exactly five `Unimplemented` acts, and Stage 6 GAP-1 closure (`HiddenToTray` → `release_input()` → `release_touch("控制窗口已关闭")` → `TouchServer::release` returning whether a press was held). Concurrent documentation edits were observed during verification; the English Stage 7 acceptance report pre-states PASS and cites a not-yet-present Chinese report and empty gates/release directories (OBS). Remaining GAP/UNVERIFIED items are the same limitations recorded by the harness (extend/VDD, real system shutdown, DWM dark-titlebar visuals, real tray mouse menu, multi-monitor/DPI, missing WebView2 runtime, release build, autostart real click, and independent GUI replay). Raw command logs from this verification were stored outside the worktree at `D:/probe_test/stage7-verify-tmp/`; only this report was written inside the worktree.