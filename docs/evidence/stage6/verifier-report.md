# 阶段 6（输入与触摸移植）独立验证报告 / Stage 6 Independent Verification Report

| 项目 | 内容 |
|---|---|
| 验证者 | stage6-verifier（团队共享任务 task-51） |
| 验证日期/时间 | 2026-12-19 02:00–02:56（Asia/Shanghai，UTC+08:00） |
| 仓库/分支/基线 | `D:\dsh projects\droid-extend`；分支 `rust-rewrite`；HEAD `16943ffea2a7da98182475d05e0c19c2ff7839c6`；工作树含阶段 6 未提交改动 |
| 最终判定 | **PASS**（限阶段 6 冻结边界；无未解决 BLOCKER/MAJOR；历史 BLOCKER 已修复并复验） |
| 工具链 | Windows；rustc 1.100.1 (20ddd0171 2026-11-25)；cargo 1.100.1 (3acc79c0c 2026-11-05)；Python 3.14.7；全部 cargo 命令 `--offline`，TEMP/TMP 指向 `rust\target\tmp\verify` |
| 验证方式 | 只读审查；未修改实现代码或他人文档；未 commit/push；未运行 auto_release；未进行真实鼠标注入（未使用 `--inject win32`）或真实桌面触摸；显示/手机设备由 harness 独占运行 |

## 1. 结论

**阶段 6「输入与触摸移植」在冻结契约边界内通过独立验证（PASS）。**

- 最终候选 `dx-app.exe` SHA256 `D9875156FA8F3A642EA14B33D56E880BF4E82F8DF8B5822E7869E63D916C9FB3`（5,221,888 B，mtime 2026-12-19 02:36:16，`--version` = `DroidExtend 3.0.0-beta.6 (stage 6: input-touch)`）在 02:43–02:52 复核期间未变化。
- 四道 Rust 门禁全部 exit 0：`cargo fmt --all --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test --workspace --offline`（36 个结果段，**1174 passed / 0 failed / 0 ignored**）、`cargo xtask check`。
- 独立探针：`probe_input.py` **140/140 PASS**（20 个场景，覆盖 CLI/映射/认证/限流/接管/看门狗/停止/NOTICE/记录模式）；`probe_session.py` **80/80 PASS**（8 个场景，覆盖 session 集成、toggle、strict、bind 失败、用法错误）。
- 仓库测试：`tests/test_touch_stage6.py` **27 tests OK**（25.582 s）；`tools/tmp/stage6-touch/old_reference.py` **45 passed, 0 failed**；`e2e_touch.py --loopback-only` **ok=true，8/8 checks**（record_count=12，oracle_count=12）。
- 真机证据（run1-record / run2-win32 / run3-strict / run4-toggle / run5-disconnect / loopback_check）由 touch-harness-dev 在同一台机器生成；verifier 逐项复核 report.json、原始 record.jsonl / events.jsonl / session_summary.json / 日志，并独立重算映射与服务端校验逻辑，未发现假阳性；所有最终证据的源 exe SHA、执行副本 SHA、`e2e_touch.py` 冻结 SHA（`5326758F…D66C`）均与最终候选一致。
- 验证期间发现并已解决的唯一 BLOCKER：D9875156 构建后 `rust/dx-core/tests/stage1_contract.rs` 仍断言 `STAGE == 5`，导致 `cargo test --workspace` 与 `cargo xtask check` 失败；lead 于 02:39:24 仅修改测试断言为 6 / `input-touch`，exe 未变，02:43 全量复跑全绿。**当前无未解决 BLOCKER/MAJOR。**
- 存在 2 项 MINOR（均为测试工具/帮助文本层面，不影响产品契约）、若干 OBS/GAP/UNVERIFIED，详见第 7 节。

## 2. 验证对象与冻结快照

### 2.1 最终候选可执行文件

| 属性 | 值 |
|---|---|
| 路径 | `D:\dsh projects\droid-extend\rust\target\debug\dx-app.exe` |
| 大小 | 5,221,888 B |
| mtime | 2026-12-19 02:36:16（+08:00） |
| SHA256 | `d9875156fa8f3a642ea14b33d56e880bf4e82f8df8b5822e7869e63d916c9fb3` |
| `--version` | `DroidExtend 3.0.0-beta.6 (stage 6: input-touch)` |
| `--version --json` | `ok=true, stage=6, stage_name=input-touch, version=3.0.0-beta.6`，附阶段 6 摘要 |
| 复核时间 | 02:43 门禁脚本、02:44 Python 复跑、02:52 最终审计三次哈希一致 |

候选演进（仅供追溯，均已被最终候选取代）：`8E2BDA92…`（任务说明中的初始候选，5,213,696 B，01:24:40）→ `7AE2F941…`（01:43:51，5,221,376 B）→ `EB5350A4…`（02:24:53）→ **`D9875156…`（02:36:16，最终冻结候选）**。任务说明中列出的初始候选哈希/大小/mtime 与最终交付不同，报告以最终冻结候选 `D9875156…` 为准（差异原因：lead 在验证期间合入 4 项收尾修复及 `STAGE=6` 常量更新并重建 exe）。

补充说明：`rust/dx-input/src/win32.rs` 的 mtime 为 02:03:05（`0DB5FD5A…160E`，12,678 B），早于最终 exe 构建时间 02:36:16。lead 说明该文件曾在 01:43 后被用于临时 `DX_INPUT_DEBUG` 调试探针，已于 02:03 完全还原；verifier 快照核对确认当前文件无调试/println 残留，最终 exe 由还原后的源码构建。

### 2.2 关键源码与脚本哈希（02:52 审计，`tools/tmp/stage6-verify/final_checks.txt`）

| 文件 | 大小 | mtime | SHA256 |
|---|---|---|---|
| `rust/dx-input/src/auth.rs` | 15,488 | 01:04:56 | `a452ab10def62dfe0ac08d44fddffbac3de523cf68729b6a53280eabd74d5dfd` |
| `rust/dx-input/src/injector.rs` | 40,019 | 01:05:46 | `74b17bac1e436910da7afa175722ed5de37a8115c4f23b91f459b1b457c88a5f` |
| `rust/dx-input/src/lib.rs` | 3,969 | 01:06:23 | `87dea29f767254859c8bfdfa5e1ead426ec25a4496ad163fb36a62ec04d74883` |
| `rust/dx-input/src/server.rs` | 37,591 | 01:04:56 | `f714b48f8218ee3b1ad259f37ca6f1bfd504ef7e4c4c9767ce6bb396423a9882` |
| `rust/dx-input/src/types.rs` | 12,538 | 01:06:00 | `d7f74a586fd54de385c78c0f4b3b488687393281c42df3911f4201592b7abcd7` |
| `rust/dx-input/src/win32.rs` | 12,678 | 02:03:05 | `0db5fd5aa3840104edaff5b7191f48a37eed0b46ea19985861726e4dd98e160e` |
| `rust/dx-input/tests/loopback.rs` | 39,592 | 01:04:56 | `1a9d93fd6bfcc036dae5e43b9c480e7664180de05fbf62a51613c77ba5ff8b21` |
| `rust/dx-input/Cargo.toml` | 399 | 12-15 00:06:39 | `41b88f4a34df27a2b15f0b18f4282237fc02320cebd3f03d6ea4ba62cb4ddc88`（未改动） |
| `rust/dx-session/src/session.rs` | 64,230 | 02:21:36 | `055890a385591c2106d33c0bfda7e78b3444a1d5f4b52f59dd8ff083822ab3ff` |
| `rust/dx-app/src/cli/input.rs` | 37,937 | 02:24:30 | `026875be859d1217a2f3737266a5ce6ec36df8de11c1d208e797d878b2e1c2da` |
| `rust/dx-app/src/cli/session.rs` | 113,770 | 02:24:31 | `869a452232b841a535ddb4dc30945b72367d1fc30b199ecf27ce812f6cdb553f` |
| `rust/dx-app/src/cli.rs` | 55,867 | 01:00:02 | `86e0056400d2d970360f628ce0586eb66b4021db994030b9fea1c20372fa3737` |
| `rust/dx-app/Cargo.toml` | 652 | 01:07:42 | `2d28c1d05e8288401d7908ee3cf474aef9d7836942f1069cb044e5938e62964c` |
| `rust/Cargo.lock` | 4,206 | 01:11:43 | `18efdf3be6a2dbd26da31865701ebabf26de8816e6d5163b05054dfc1e575c8f` |
| `rust/dx-core/src/lib.rs` | 3,388 | 02:34:06 | `05ccfbb86ee92f858d6288e4b8810ce325f0f2f19f872cd487a0da86784deb59` |
| `rust/dx-core/tests/stage1_contract.rs` | 92,699 | 02:39:24 | `46e44ddc43bb92651be519d6ab992b72c5334626f560597a0d3ca0cf355ccb66`（仅测试断言修复） |
| `tests/test_touch_stage6.py` | 70,674 | 02:29:59 | `581ae7c68735e7728d6cfeff5f94c380af0509699a3dfdb63000413cdc9e4f3e` |
| `tools/tmp/stage6-touch/old_reference.py` | 30,068 | 00:56:39 | `b5949b31ed73d6b56282d6e9cd364e8ce8c93346c51e7c99099636616504e71a` |
| `tools/tmp/stage6-touch/e2e_touch.py` | 74,670 | 02:29:59 | `5326758f776b63da347a92b384189d6df9b9b9fc3b0fa14310ae83105e25d66c` |

## 3. 环境与方法

- 主机：Windows，物理桌面 `2560x1600`（`left=0, top=0`），虚拟桌面同为 `2560x1600`（当前为单显示器环境）。
- 构建/测试环境：Rust 1.100.1、Cargo 1.100.1、Python 3.14.7；`TEMP=TMP=D:\dsh projects\droid-extend\rust\target\tmp\verify`；cargo 全部 `--offline`；git 使用 `D:\dsh projects\.tools\git\cmd\git.exe`。
- 只读验证方法：
  1. 逐条对照 `tools/tmp/stage6-contract.md`（§1 协议/认证、§2 公共 API/注入/日志、§3 必测项、§4 分工、§5 CLI、§6 验收清单）审查源码与测试；
  2. 独立复跑门禁与 Python 脚本并保存原始日志；
  3. 自写独立探针（不依赖项目内测试代码的断言）：独立实现 9 字节协议编解码、HMAC-SHA256、socket 认证、坐标公式/银行家舍入对照、CLI 子进程与记录文件解析；
  4. 对 harness 真机证据做原始文件级复核：校验哈希/计数/时间戳/坐标/日志，并用独立脚本重算期望 tick 与手势序列；
  5. 仅使用 `record`/`null`/loopback/CLI 查询模式；不向真实桌面注入鼠标，不触碰显示设置/手机。
- 原始记录位置：`tools/tmp/stage6-verify/`（`gates_final/`、`probes/`、`probes_out/`、`py/`、`final_checks.txt`、`evidence_final_*.txt`、审计脚本与早期门禁日志）；真机证据位置：`tools/tmp/stage6-touch/evidence/`。

## 4. 门禁结果（最终候选 D9875156，02:43–02:44 复跑）

脚本 `tools/tmp/stage6-verify/gates_final/run_gates.ps1`（TEMP/TMP 指向工作区，cargo 离线）；汇总见 `gates_final/summary.txt`。

| 门禁/测试 | 结果 | 耗时/备注 | 日志 |
|---|---|---|---|
| `git status --short` / `git diff --stat` | 已记录；10 个修改文件（+1082/−20），7 个未跟踪路径；无意外删除 | HEAD `16943ff…`，分支 `rust-rewrite` | `gates_final/git_status_branch.txt`、`git_diff_stat.txt`、`git_diff.patch` |
| `cargo fmt --all --check` | **exit 0** | 839 ms | `gates_final/fmt.log` |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | **exit 0** | 314 ms | `gates_final/clippy.log` |
| `cargo test --workspace --offline` | **exit 0** | 21,813 ms；36 个 `test result` 段：**1174 passed / 0 failed / 0 ignored** | `gates_final/test.log`、`test_summary_lines.txt` |
| `cargo xtask check` | **exit 0** | 21,554 ms | `gates_final/xtask.log` |
| `python tests/test_touch_stage6.py`（`DX_APP_EXE` 指向最终 exe） | **exit 0** | `Ran 27 tests in 25.582s` / `OK`（日志含一条非失败的 `ResourceWarning`） | `gates_final/py_test_touch_stage6.log` |
| `python tools/tmp/stage6-touch/old_reference.py` | **exit 0** | `old_reference baseline: 45 passed, 0 failed`（注：任务说明写 40/40，当前脚本版本为 45 项） | `gates_final/py_old_reference.log` |
| `python tools/tmp/stage6-touch/e2e_touch.py --loopback-only --run verify-loopback ...` | **exit 0** | `ok=true`，8/8 checks；record_count=12，oracle_count=12 | `gates_final/py_e2e_loopback.log`、`tools/tmp/stage6-verify/evidence/` |

逐 crate 测试计数（`cargo test --workspace --offline`）：

| crate / 测试目标 | passed | failed | ignored |
|---|---:|---:|---:|
| dx-app lib / main / stage3_cli / stage4_cli / stage5_gap03_cli | 107 / 0 / 9 / 10 / 15 | 0 | 0 |
| dx-core lib / stage1_contract | 132 / 48 | 0 | 0 |
| dx-device lib / stage2_contract | 252 / 74 | 0 | 0 |
| dx-display lib | 66 | 0 | 0 |
| **dx-input lib / loopback** | **35 / 16** | 0 | 0 |
| dx-media lib | 115 | 0 | 0 |
| dx-protocol lib / stage3_contract / vectors_clock / vectors_touch / vectors_uplink / vectors_video | 3 / 53 / 18 / 20 / 8 / 9 | 0 | 0 |
| dx-session lib / server_loopback / session_behavior / stage3_contract | 80 / 17 / 6 / 59 | 0 | 0 |
| dx-shell lib / dx-update lib / xtask main | 3 / 3 / 16 | 0 | 0 |
| doctests（10 个 crate） | 0 | 0 | 0 |

门禁历史备注：02:38 在最终候选 D9875156 上首次复跑时，`cargo test --workspace --offline` 与 `cargo xtask check` 失败于 `rust/dx-core/tests/stage1_contract.rs:200-205` 的 `assert_eq!(dx_core::STAGE, 5)`（实际 `STAGE=6`，left 6 right 5）。lead 于 02:39:24 修改该测试断言为 6 / `input-touch`（仅测试改动，exe 未重建，仍为 D9875156）；02:43 全量门禁复跑全部通过。已在 02:39 复跑 probes 并通过。

## 5. 独立探针结果

探针脚本：`tools/tmp/stage6-verify/probes/probe_input.py`、`probe_session.py`；原始输出：`tools/tmp/stage6-verify/probes_out/probe_input_final.log`、`session_probe_final.log`、`input_probe_results.json`、`session_probe_results.json`。

### 5.1 协议/认证/注入/服务端探针（`probe_input.py`：140/140 PASS）

覆盖 20 个场景：`static_cli`、`map_and_desktop`、`auth_vector_cli`、`source_literals`、`s1_basic_record_off`、`s1b_null_nonjson`、`s2_notices`、`s3_double_click`、`s4_strict_auth_success`、`s5_strict_bad_proof`、`s6_strict_legacy_and_order`、`s7_rate_limit_default_and_cooldown`、`s8_rate_limit_recovery_and_window`、`s9_compat_legacy`、`s10_takeover_and_old_eof`、`s11_watchdog_release`、`s12_stop_with_held_and_teardown`、`s13_scroll_and_click`、`s14_bind_failure_and_runtime_error`、`s15_secret_length_and_empty`。

关键结果：
- **9B 记录与 AUTH 向量**：默认 secret `00..1f`、nonce `0x11223344` 时，`input auth-vector` 输出 message `44726f6964457874656e6420746f756368206175746820763144332211`、HMAC `f1025801822045d2e282f36783648e02b996c33ae82e92ef8d58d3dacc8d234f`、proof `f1025801822045d2e282f36783648e02`、challenge `0701a0010044332211`、4 个响应 `0701a10100f1025801 / 0702a10100822045d2 / 0703a10100e282f367 / 0704a1010083648e02`；与独立 Python HMAC 实现及自定义 secret/nonce 结果一致。Loopback strict 握手收到 `action=7, x=0xA001, y=1` 的 9 字节 challenge，nonce 每连接不同；4×9B 响应后 `authenticated_clients` 递增。
- **Strict/Compat/Off**：strict 正确 proof 可发送触摸并产生记录；错误 proof、旧客户端首条非 AUTH 记录、乱序/缺失响应均被拒绝（`rejected_auth` 递增、日志 `触摸认证失败: 127.0.0.1:<port>`、连接关闭且无注入）；compat 未认证旧客户端放行且 `旧版手机客户端（未认证）已连接: …（兼容模式放行）` 仅记录一次、`legacy_clients=1`、`authenticated_clients=0`；off 模式无挑战，直接处理触摸。
- **限流**：默认窗口/阈值（10 s 内 ≥5 次）下第 5 次失败后精确出现一次 `触摸认证失败次数过多，暂停接受连接 10 秒`；冷却期内第 6 个连接被立即关闭（无 challenge、无额外失败日志、`rejected_auth=6`、`clients=6`）；短窗口/短冷却/阈值=2 场景验证冷却后恢复、滑动窗口旧失败过期后可再次认证成功。
- **H5 修复与生命周期**：
  - 接管：A 按住时 B 接入 → 旧状态释放，记录依次含 `LEFTUP(4)`、新连接 `MOVE/LEFTDOWN/MOVE/LEFTUP`；日志顺序 `触摸手势已被重置（新连接接管）` < `触摸通道已断开` < `触摸通道已连接(B)`；A 的旧 socket 被服务端关闭；A EOF 后 B 的按住/点击不被释放且 B 坐标正确（原 H5 旧连接 EOF 误释放新连接问题未复现）。
  - 断开/看门狗：持握连接 EOF → `LEFTUP` + `触摸手势已被重置（手机断开）` + `触摸通道已断开`；看门狗在连接保持时 emit `LEFTUP` 并仅记录一次 `触摸手势已被重置（手机长时间没有动作）`，之后 stop 不重复释放。
  - stop：持握状态在 duration 到期/stop 时释放 `LEFTUP`，日志 `触摸手势已被重置（触摸服务已停止）`、`触摸通道已断开`；汇总 JSON 的 `stats.active_client=null`（修复后先 stop 再采样 stats），端口关闭、连接收到 EOF、退出码 0；bind 失败/记录文件不可创建返回明确 runtime error（exit 1 / JSON `ok:false`）。
  - 双指滚动/右键：SCROLL 同时带 dx/dy 时按阈值产生 WHEEL(`0x0800`)/HWHEEL(`0x1000`) 记录（data ±120），右键记录 `RIGHTDOWN(8)` 后 ~20 ms `RIGHTUP(0x10)`；双击第二击坐标吸附到首击坐标，`double_clicks=1`。
- **NOTICE 强类型**：code 1/2/3/99 → `NoticeKind` 的 `screen_off`/`screen_on`/`app_gone`/`other`；`notices` 数量=4，对应文本日志逐字出现，且 NOTICE 不写入注入 record 文件。
- **D6 日志字面核对**：探针脚本内置 25 条契约字面量扫描 + 实际运行日志比对；源码扫描结果全部 `OK`（见 `final_checks.txt` 的 `LIT` 行）。运行期已观察：监听/已连接/断开、握手成功/失败/限流/兼容放行、手势重置（接管/断开/看门狗/停止）、控制开启/关闭、toggle、NOTICE 三条文本、错误码与 usage/runtime user_message。`触摸坐标已跟随显示器移动到…` 由 `injector.rs` 单测覆盖（源码 + `injector.rs:934/962/992` 断言）；`系统拒绝了触摸注入（SendInput 返回 0）…`、`触摸被系统吞掉了（SendInput 说成功，光标不动）…` 仅完成源码常量/分支审查（见 UNVERIFIED）；`按住超过 … 秒没有动作`、`控制窗口已关闭` 由 dx-input 单测/loopback 测试覆盖。
- **CLI（`input`）**：`--help`/子命令帮助/未知子命令/缺失参数/非法值/互斥选项（`--inject record` 需 `--record`，`--record` 仅配 record）均按预期退出码 0/2；非法值（rect/nx/port/auth/inject/duration/secret 等）返回中文错误与标准提示；`--json` 用法错误返回 `{ok:false,error,user_message}`（无 `command` 键，见 OBS-3）；`map`/`desktop`/`auth-vector` 的 JSON 结构与契约一致。

### 5.2 session 集成探针（`probe_session.py`：80/80 PASS）

覆盖 8 个场景：`s8_session_help`、`s1_default_off`、`s2_on_record_off`、`s3_toggle_off`、`s4_toggle_on`、`s5_strict_auth`、`s6_bind_failure`、`s7_usage_errors`。

- 默认 off：summary `touch` 对象键集合与默认值符合契约（enabled=false、active=false、port=0、auth=compat、计数全 0、active_client=null），无触摸日志/事件。
- `--touch on --touch-inject record --touch-auth off --touch-port 0`：启动触摸服务；summary `touch` 快照显示 `enabled=true`、`active=false`、客户端/事件/接收计数符合实测；日志含 `触摸通道监听 127.0.0.1:<ephemeral>`、`触摸控制已开启（点按/拖动/双指滚动/双指轻点=右键）`、`触摸通道已连接: …`、`触摸通道已断开`、`触摸通道已停止`；record 文件为 `[MOVE, LEFTDOWN, MOVE, LEFTUP]`；退出后端口拒绝连接。
- `--touch-toggle-at 0.9`（开→关）：日志 `touch toggle at 0.900s: touch off`、`触摸控制已关闭（画面照旧，手机上的触摸不再控制电脑）`、`触摸通道已停止`；客户端收到 EOF，持握状态释放 `LEFTUP` + `触摸手势已被重置（触摸服务已停止）`；端口关闭；`SessionEventKind::TouchChanged{enabled:false}` 事件发出；summary 中 `touch.enabled` 保持 true（“曾经启用”语义，见 OBS-1）、`active=false`。
- 默认 off 后 `--touch-toggle-at 0.8`（关→开）：toggle 前无监听/无控制日志；到点后出现 `touch toggle at 0.800s: touch on`、监听、开启日志；随后触摸客户端录制到 tap 记录；`TouchChanged{enabled:true}` 事件发出；退出时 `touch.enabled=true`。
- `--touch-auth strict`：旧客户端连接被拒、日志 `触摸认证失败: 127.0.0.1:<port>`、`rejected_auth>0`、`legacy_clients=0`、`authenticated_clients=0`；认证成功的客户端可注入且记录仅来自认证后的记录。
- 端口被占用导致触摸启动失败：session 仍正常完成（`ok=true`，rc 0），日志含 `触摸通道启动失败: …` 前缀；touch 快照 `enabled=false`、`port=0`，无 `touch_changed` 事件，无 record 文件。
- `session` 用法错误 9 类（`--touch-secret` 过短/奇数 hex/非 hex、`--touch-inject record` 缺 record、有 record 但 inject 非 record 等）返回 rc=2 和中文错误；`--json` 返回 `ok:false`。
- 日志一致性：summary `logs` 与 stderr 行逐行匹配；`events` 中 `state_changed`/`capture_started`/`stopping`/`stopped` 及 `touch_changed` 顺序/字段符合预期。

### 5.3 坐标映射与 CLI 向量

- 独立公式对照 5 组矩形/桌面组合（含负坐标多屏 `[-1920,0,1920,1080]` / `[-2560,-180,2560,1440]` 等）+ CLI 60 点扫描：全部与 `screen_x = rect.left + nx/65535*max(rect.width-1,1)`、`abs_tick = round((screen_x-desk.left)*65535/max(desk.width-1,1))` clamp 0..=65535 一致。
- 600 点银行家舍入对照旧 `old_reference.map_point`：无偏差（在允许的 .5 边界 ≤1 tick 范围内）。
- `input desktop`（物理/虚拟均 2560x1600）；`map --rect`/`--desktop` 显式矩形与默认值行为；`map --device DISPLAY1` 成功、未知 device 回退到虚拟桌面（见 `probes_out/input_probe_results.json`）。
- `input map --json` 键：`ok,command,map,nx,ny,x,y,screen_x,screen_y,dx,dy,desktop,rect`；`rect` 为 `null` 或四字段对象；非 JSON 输出格式与契约一致。
- 4 项收尾修复复核（对照 lead 02:24–02:36 说明）：
  1. **touch_ever_enabled 语义**：`dx-session/src/session.rs:1615-1625` 快照 `enabled=touch_ever_enabled`、`active=touch_running`；`start_session` 重置、启动成功置 true；探针 s2–s6 与 run4 证据确认默认 off=false、启动失败=false、开→关后 enabled=true active=false、关→开 true；已按设计工作（语义见 OBS-1）。
  2. **input serve 先 stop 后 stats**：`rust/dx-app/src/cli/input.rs` cmd_serve 顺序已调整；probe_input s12 验证连接仍活跃/持握时 duration 到期后 summary `stats.active_client=null`，且 stop teardown 仍发出 `LEFTUP` 与重置/断开日志。
  3. **--secret 严格 32 字节**：serve 对短密钥（1 字节、63 hex、66 hex）返回 usage error（rc=2），64 hex 接受；空值/inline 空串被拒绝；auth-vector 仍允许任意非空 hex（帮助已说明）。
  4. **帮助文案**：`input --help` 显示 `--rect … (default: virtual desktop)`、`--double-click-ms … (default: system value, clamped 100..=1000)`、`--secret … Fixed 32-byte auth secret`；行为见 MINOR-2（显式 override 未 clamp）。

### 5.4 代码质量/公共 API/依赖

- 公共 API：`rust/dx-input/src/lib.rs` 的模块/re-export 与契约 §2 完全对应；`TouchServer` 方法 `new/start/port/set_rect/set_device/release/stop/stats/active_client` 存在；`TouchServer: Send` 由编译与测试保证。
- unsafe：`rust/dx-input` 中 `win32.rs` 有 19 处 `unsafe` 语句并带模块级 `#![allow(unsafe_code)]`；其他 dx-input 源文件无实际 `unsafe`（仅 `lib.rs` 第 7 行文档注释提到 unsafe）；未发现 dx-input 之外新增的 unsafe 代码。
- 依赖：`rust/dx-input/Cargo.toml` 未改动，仅 `dx-protocol` + `dx-core`（无外部新 crate）；`rust/Cargo.lock` 仅增加 dx-app 对 `dx-input` 的 1 行引用；`rust/dx-app/Cargo.toml` 仅增加本地 path 依赖 `dx-input`。
- workspace lints/文档：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo xtask check` 全绿；`dx-input` 公共项含 doc 注释（工作区 `missing_docs=warn` 未产生警告）。
- 线程/锁/停止：`server.rs` 显式 Mutex 保护共享状态；reader 线程使用超时/停止标志与 `shutdown(Both)`；`stop()` 幂等并 join 线程（dx-input 单测/loopback 与 s12 探针覆盖停止后端口关闭、连接 EOF、stats 保留、<300 ms 空闲停止目标由测试覆盖）；无忙等。
- 契约 §3 必测 11 项在 `dx-input` 单测（35）+ `tests/loopback.rs`（16）中均有对应实现，集成测试使用临时端口/record/null/`desktop_override`，未触碰真实桌面；真机输入由 harness 运行。

## 6. 真机证据审查（harness 在同一主机生成，verifier 独立复核原始数据）

证据根目录：`tools/tmp/stage6-touch/evidence/`；`e2e_touch.py` 冻结 SHA256 `5326758f776b63da347a92b384189d6df9b9b9fc3b0fa14310ae83105e25d66c`（74,670 B，mtime 02:29:59，与当前磁盘文件及全部 report 的 `script_sha256` 一致）。

| 证据目录 | 模式/结果 | 候选/脚本哈希核对 | checks | 关键原始事实 |
|---|---|---|---|---|
| `loopback_check` | loopback `ok=true` | `loopback_report.json` script_sha `5326758f…`；无 `dx_app_info` 字段 | 8/8 | record_count=12，oracle_count=12；8 checks 全 PASS（不涉及真机/注入） |
| `run1-record` | record 模式，真实手机 adb 手势，无 win32 注入 | 源 exe 与 exec SHA 均 `d9875156…`；script_sha `5326758f…`；report mtime 02:38:04 | 12/12 | record 61 行（MOVE 49、LEFTDOWN 5、LEFTUP 5、RIGHTDOWN 1、RIGHTUP 1）；events=0（仅无 tk 事件）；4 个手势序列匹配；touch 快照 clients=2、events=49、received=49、legacy=1、double_clicks=1、active=false；日志含旧版客户端放行一次；session rc=0；elapsed 16,036 ms，frames 1,672 |
| `run2-win32` | win32 模式，真实手机手势注入 tkinter 测试窗口（harness 执行；使用 Temp 同字节副本） | 源 exe 与 exec SHA 均 `d9875156…`；`temp_copy=true`（exec_path 指向 `%LOCALAPPDATA%\Temp\stage6-touch\dx-app.exe`；原因：workspace exe 在该环境被系统静默禁止注入，副本字节相同）；script_sha `5326758f…`；report mtime 02:40:49 | 13/13 | tkinter 收到 press=6、release=6、motion=42（另 enter）；tap=749,449；double press=623,399（gap 102.3 ms）；drag 539,349→960,549（41 motions）；long-press 左 press/release + 右 click 876,499；`cursor_moved_by_injection`：before=(2557,1303)，after=(876,499)，与最后手势期望 (875.75,499.49) 差 ≤3 px；touch 快照同 run1；日志含旧版放行一次；session rc=0 |
| `run3-strict` | strict 模式，真实手机旧客户端 rapid taps，record 模式验证无注入 | exe/exec sha `d9875156…`；script_sha `5326758f…`；report mtime 02:38:44 | 12/12 | record=0、events=0；touch：auth=strict、clients=7、rejected_auth=6、authenticated=0、legacy=0、events=0；日志恰好 5 条 `触摸认证失败: …` + 1 条 `触摸认证失败次数过多，暂停接受连接 10 秒`；冷却期第 7 连接无 challenge/无日志；rapid taps=22；session rc=0 |
| `run4-toggle` | record 模式；`--touch-toggle-at 12.0` 开→关 | exe/exec sha `d9875156…`；script_sha `5326758f…`；report mtime 02:39:18 | 15/15 | toggle 前 tap 产生 4 条 record `[MOVE(0xC001), LEFTDOWN(2), MOVE(0xC001), LEFTUP(4)]`；toggle 后 double/drag/long_press 不再产生 record；events=0（仅 enter 事件）；日志 `touch toggle at 12.000s: touch off`、`触摸通道已断开`、`触摸通道已停止`、`触摸控制已关闭（画面照旧，手机上的触摸不再控制电脑）`；summary events 含 `touch_changed` at_ms=12056 detail enabled=false seq=8；touch 快照 clients=2、events=2、received=2、legacy=1、active=false；session rc=0 |
| `run5-disconnect` | record 模式；真实设备 motionevent DOWN 后 force-stop，测试 host EOF 释放 | exe/exec sha `d9875156…`；script_sha `5326758f…`；report mtime 02:39:53 | 14/14 | record 64 行：前 61 条为 4 个手势（tap/double/drag/long-press）；随后 3 条（0 基索引 #61/#62/#63）为 hold MOVE(19195,18423)、LEFTDOWN、LEFTUP；最后 LEFTUP 紧接 LEFTDOWN 之前无设备 UP；日志 `触摸手势已被重置（手机断开）` 一次、`触摸通道已断开`；force-stop 延迟 154.5 ms；touch events=50、active_client=null；session rc=0 |

### 6.1 原始文件与报告一致性复核

- 审计脚本：`tools/tmp/stage6-verify/audit_final_evidence.py`、`audit_logs.py`、`audit_final_raw.py`、`check_final.py`；输出 `evidence_final_summary.txt`、`evidence_final_logs.txt`、`evidence_final_raw_audit.txt`、`final_checks.txt`。
- 全部 5 个 run 的 `report.json` 均 `ok=true`，全部 checks `ok=true`，`dx_app_info.sha256 == dx_app_info.exec_sha256 == d9875156…`，`script_sha256 == 5326758f…`，`record_count`/`event_count` 与原始 `record.jsonl`/`events.jsonl` 实际行数一致。
- 独立用 `old_reference.py` 的映射公式重算所有 gestures 的 `expected_screen`/`expected_tick`：全部与 report 字段一致；独立解析 `record.jsonl` 验证 run1 61 条、run4 4 条、run5 64 条及 run2 `events.jsonl` 55 条（enter 1 + press 6 + release 6 + motion 42）；未发现伪造计数或坐标错误。
- run2 原始 `events.jsonl` 逐条核对：tap press 749,449 → release 749,449；double press 623,399 两次（release 间隔 102.3 ms）；drag press 539,349 → 多个 motion → release 960,549；long-press 左 press/release 876,499，随后右 press/release（间隔约 20.5 ms）；tkinter 窗口 rect 300,200,900,500 对应屏幕坐标换算一致。
- 日志复核：`session_summary.json.logs` 与 `session_stdout.txt` 行数/内容一致（run1–5 分别 41/37/54/57/42 行）；run1/2 各有一次初始未认证即断开的探测连接（clients=2 的来源，无失败日志）以及恰好一次旧版手机客户端兼容放行日志；run3 恰好 5 条失败日志 + 1 条暂停日志，cooldown 第 7 连接无日志；run4 toggle 时间/事件/关闭日志一致；run5 断开重置/断开/停止日志与记录序列一致。
- `e2e_touch.py` 判定逻辑审查：可信点包括①同时记录源 exe 与执行副本哈希并校验 Temp 副本字节一致；②record 模式检查 tkinter 无 press/release/wheel 事件，且仅有 enter 或 0 事件；③win32 模式把 tkinter press/release/motion 坐标与按旧 oracle 公式预计算期望点比对（带像素容差），双击/长按右键有专门断言；④toggle 场景只对 toggle 前手势做完整序列匹配、toggle 后要求无新注入记录；⑤disconnect 场景专门验证 host EOF 特征（最后 LEFTUP 紧邻 LEFTDOWN、之前无设备 UP 记录）与释放日志；⑥strict 场景验证失败日志计数、无 legacy/authenticated、无注入记录与限流日志恰一次；⑦脚本不含 `SetCursorPos`/`mouse_event` 等旁路注入。
- 证据审查发现的两点限制/偏差：①run5 前 61 条手势记录用当前 `e2e_touch.match_gesture_sequence` 的 4-tick 盒容差做全序列匹配时，drag 中第 51 条 MOVE tick `(24593,22519)` 超出末点盒上限 10 tick（约 0.39 px，真实 adb 采样抖动），第 52 条回到精确末点 tick `(24583,22511)` 后 LEFTUP；run5 report 只检查 hold 释放而未做全序列匹配，见 MINOR-1；②run2 的 win32 光标断言现名为 `cursor_moved_by_injection`，仅验证注入使光标到达最后手势点附近（≤3 px），并不要求恢复到注入前位置；这与旧 Python 行为及契约一致，但“光标还原”措辞应改为“注入移动光标”以免误解（OBS-5）。
- 并发干扰记录：`tools/tmp/stage6-touch/failed_attempts/run2-win32-0231/` 归档了旧候选 `EB5350A4…` 上一次 run2 失败（3 个 checks 失败：gesture_tap/gesture_double_tap/cursor_moved_by_injection，script_sha 同为 `5326758f…`），原因为验证期间外部物理鼠标/输入并发移动（events.jsonl 可见 press 后 0.3–3 ms 出现窗口外 leave/enter 抖动）；该失败尝试未被计入正式证据，最终 run2 在 D9875156 上光标静置后 13/13 通过。

## 7. 问题清单（BLOCKER / MAJOR / MINOR / OBS / GAP / UNVERIFIED）

### BLOCKER（未解决：无）

| 编号 | 状态 | 描述与证据 | 处置/建议 |
|---|---|---|---|
| B-1（已解决） | **已关闭** | 最终候选 D9875156 首次门禁（02:38）失败：`rust/dx-core/tests/stage1_contract.rs:200-205` 仍断言 `dx_core::STAGE == 5`，实际 `STAGE=6`（`cargo test --workspace --offline` 与 `cargo xtask check` exit 101；47 passed, 1 failed，其余 suite 全过）。 | lead 02:39:24 修改为 6 / `input-touch`（仅测试，未重建 exe）；02:43 复跑 fmt/clippy/test/xtask 全 exit 0（1174 passed）。已记录于本报告，验收可引用。 |

### MAJOR（未解决：无）

无未解决 MAJOR。

### MINOR（2 项，均为测试/帮助文本层面，不阻塞阶段 6 验收）

1. **MINOR-1：run5 全序列匹配盒容差偏紧，且 run5 report 未做全序列检查。**
   - 证据：`tools/tmp/stage6-touch/evidence/run5-disconnect/record.jsonl` 前 61 条按 `e2e_touch.match_gesture_sequence`（4 tick 盒容差）匹配得到 `drag: drag MOVE tick (24593, 22519) outside box [13806, 14334]..[24583, 22511] at #51`；实际下一 tick 回到精确末点 `(24583,22511)`，之后 LEFTUP，完整序列 4 手势 = 61 条 + hold 3 条 = 64 条与 report 一致。`report.json` 的 checks 仅覆盖 hold 释放（`hold_release_*` 等），未包含 record 全序列匹配。
   - 影响：不影响注入正确性（坐标偏差约 0.39 px，属真实 adb 输入采样/坐标量化）；但同一脚本若用于 run5 的全序列断言会产生假阴性，且证据对 run5 的“4 手势 + hold”完整性依赖人工复核。
   - 建议：将盒容差放宽到 ≥12 tick（或对末点单独判定、允许最后一个 MOVE 在容差内），并在 run5 report 增加 `record_matches_gesture_sequence` 检查；不要求重新生成现有证据（verifier 已独立复算通过）。

2. **MINOR-2：`input serve --double-click-ms` 显式 override 未按帮助文字 clamp，帮助措辞存在歧义。**
   - 证据：`input --help` 显示 `--double-click-ms N  Double-click window override in ms (default: system value, clamped 100..=1000)`；`rust/dx-app/src/cli/input.rs:423-429` 接受任意 `1..=u32::MAX`，`rust/dx-input/src/server.rs:843-845` 对显式 `Some(v)` 直接使用、仅在系统默认分支 clamp；verifier 实测 `input serve --port 0 --duration 0.01 --inject null --double-click-ms 1 --json` exit 0（`ok=true`）。
   - 影响：仅诊断性 CLI 覆盖参数；契约允许 config override，但帮助容易被理解为 override 也会 clamp。可改用 `clamp(100,1000)` 或改文案为“override（默认系统值限制 100..=1000）”；不阻塞阶段 6。

### OBS（观察项/非缺陷，建议文档化）

1. **OBS-1：`touch.enabled` 为“曾经启用”语义。** `touch_snapshot.enabled = touch_ever_enabled`，因此运行时 toggle 关闭后 summary 仍 `enabled=true, active=false`；`probe_session.py` 与 run4 均按此断言。建议在用户文档/阶段 7 说明 `enabled` 与 `active` 的区别（或后续引入更直白的 `ever_enabled` 字段）。
2. **OBS-2：启动顺序/事件。** 正常启动时日志顺序为 `触摸通道监听 …` 先于 `触摸控制已开启…`；启动成功不发出 `TouchChanged` 事件（仅运行时 toggle 发出）。`probe_session.py` 以 OBS 断言记录；与当前契约/lead 决定一致，建议文档化。
3. **OBS-3：CLI JSON/帮助细节。** usage error 的 `--json` 输出键为 `{ok:false,error,user_message}`（不含 `command`）；`input --help` 未列出解析器兼容接受的隐藏选项（`--data-dir`/`--config`/`--legacy-settings`/`--log`/`--root`）；`auth-vector` 允许任意非空 hex 密钥（help 已注明），而 `serve/session --secret` 强制 32 字节。均不影响正常路径，建议验收报告备注。
4. **OBS-4：任务说明的 oracle 计数与当前脚本不一致。** 任务说明写 oracle 40/40，`old_reference.py` 当前版本实际输出 `45 passed, 0 failed`；脚本本身 exit 0。记录以免验收文档引用旧数字。
5. **OBS-5：win32 光标检查语义。** run2 检查名为 `cursor_moved_by_injection`（旧版曾名 `cursor_restored_after_gestures`），只要求注入后光标位于最后手势点 ±3 px，不要求恢复到注入前 (2557,1303)；旧 Python 与契约均未要求还原光标，建议验收措辞用“注入移动光标”而非“光标还原”。
6. **OBS-6：record/json 审计注意点。** report 的 `logs` 字段恒为空 dict，真实日志位于 `session_summary.json.logs` 与 `session_stdout.txt`；`events.jsonl` 的坐标是屏幕坐标（含窗口偏移）。这属于 harness 输出格式，验收引用时需指向正确字段。
7. **OBS-7：测试日志非失败噪声。** `tests/test_touch_stage6.py` 日志含 ResourceWarning（未关闭 socket/临时对象），27 tests 全过；建议后续清理但不影响验收。
8. **OBS-8：历史证据说明。** `touch_20261219_024452/` 是同一冻结脚本的额外 loopback 复跑（8/8，ok=true）；`failed_attempts/run2-win32-0231/` 为旧候选 EB5350A4 外部鼠标干扰存档（位于 `tools/tmp/stage6-touch/failed_attempts/`，不在 evidence 根下）；正式证据根下 7 个目录均与 D9875156/冻结脚本一致。

### GAP / UNVERIFIED（受只读角色与环境限制，已如实记录）

1. **GAP-1：宿主 GUI/托盘/控制窗口集成未端到端验证。** Rust CLI 中仅 `--touch-toggle-at` 调用 `SessionHandle::set_touch`；`SessionHandle::release_input` 的接口与命令处理存在（`dx-session/src/session.rs:585-598, 874-877`，调用 `server.release("控制窗口已关闭")`），但没有任何 Rust GUI/托盘调用方，也无 CLI 端到端用例触发 `ReleaseInput`；旧 Python `host/app.py` 调用的是旧实现。建议在阶段 7 GUI 集成补测（或加 `release_input` 的 session 集成单测）。
2. **UNVERIFIED-1：真机 e2e（run1–run5）由 harness 在同一主机执行，verifier 未独立重放真实手机/真机注入。** verifier 独立复跑了 `--loopback-only`（8/8）、全部门禁/仓库测试、独立探针，并逐文件复核 harness 原始输出与判定逻辑；未独立执行 `adb shell input` 或 `--inject win32`（任务禁止）。
3. **UNVERIFIED-2：Win32 注入错误分支未在真实环境触发。** `SendInput 返回 0`（权限不足）与 `SendInput 成功但光标不动`（被系统吞掉，连续 8 次冻结检测）两条日志/释放行为仅做源码审查（`injector.rs:31-36, 256, 271-272`）与契约字面核对；真实触发需向真实前台窗口注入/构造权限或冻结场景，受只读约束未验证。
4. **UNVERIFIED-3：多指手势仅 loopback 覆盖。** 真机 `adb shell input` 不能发送多点触控；双指滚动/倾斜/多指路径由 dx-input loopback 探针（SCROLL 记录）和仓库测试验证，run1–run5 均未做真实多指手势。
5. **UNVERIFIED-4：显示器移动/热插拔后的坐标跟随日志未运行时触发。** `触摸坐标已跟随显示器移动到 …` 由 `injector.rs` 单元测试（fake desktop override / device sync）验证，运行期因不能改显示设置而未观测；真实多屏负坐标/DPI 也仅通过 `--rect/--desktop` 合成数据与旧 oracle 对照验证（主机当前单屏 2560x1600）。
6. **UNVERIFIED-5：旧 2.4.9 APK 兼容以 loopback + 旧客户端记录为准。** 独立探针模拟旧客户端协议（不处理 AUTH、直接发 DOWN）：Compat 放行并只记一次 legacy 日志、Strict 拒绝并触发限流；run3 真机 rapid taps 的失败次数/限流日志与旧客户端行为一致。verifier 未独立确认 APK 版本号或安装新客户端（按任务已知偏差接受）。

## 8. 范围与限制

- 本报告只覆盖阶段 6 冻结边界（`dx-input` 新实现、`dx-session`/`dx-app` 触摸集成、CLI/协议/测试/证据），不评价阶段 7 GUI/托盘集成、不评价 release 发布结论。
- 只读验证边界：未修改任何实现代码、契约或他人文档（仅新增本报告与 `tools/tmp/stage6-verify/**` 验证产物）；未 git commit/push；未执行 auto_release；未以管理员/UAC 运行；未修改显示/VDD/手机状态；未使用 `--inject win32` 或真实桌面触摸。
- harness 与本机共用同一桌面环境与手机；run2 期间曾发生一次外部物理鼠标并发移动导致旧候选失败，已归档 `failed_attempts` 并在最终候选上重跑通过；verifier 在 run2 重跑期间未执行任何鼠标注入（其并行操作仅限 `old_reference.py` record/null/loopback，02:31:33 已结束）。
- 最终候选 exe 与关键源码/脚本哈希在 02:52 复核；此后若 lead 重建 exe 或修改任何阶段 6 源码，本报告的 PASS 结论需重新验证（报告以 D9875156 + 上述哈希为冻结对象）。
- 证据完整性：本报告引用的所有关键数字均可在 `tools/tmp/stage6-verify/**` 与 `tools/tmp/stage6-touch/evidence/**` 原始文件中复现；verifier 自写脚本位于 `tools/tmp/stage6-verify/probes/`、`check_final.py`、`audit_*.py`。

## 9. 验收建议

1. 阶段 6 验收报告可引用本报告结论 **PASS**、验证对象 SHA256 `D9875156…`、门禁/探针数字与第 7 节问题清单；建议冻结当前 exe 与证据目录（不再重建）。
2. 发布前可选择性处理：MINOR-2（帮助/override clamp 一致化）、MINOR-1（run5 容差/report 补序列检查）为低成本项；即使不处理，均不影响阶段 6 功能验收。
3. 将 GAP-1（GUI/托盘 `release_input` 调用方）纳入阶段 7 集成验证；在用户文档中说明 OBS-1（enabled=曾经启用）与 OBS-5（光标不还原）。

## 10. English Summary

**Verdict: PASS** for Stage 6 (input and touch port) within the frozen contract boundary. No open BLOCKER or MAJOR findings remain.

- **Artifact verified:** `rust/target/debug/dx-app.exe`, 5,221,888 bytes, mtime 2026-12-19 02:36:16 (+08:00), SHA256 `D9875156FA8F3A642EA14B33D56E880BF4E82F8DF8B5822E7869E63D916C9FB3`; `--version` reports `DroidExtend 3.0.0-beta.6 (stage 6: input-touch)`. The executable hash was unchanged across gate reruns (02:43), Python reruns (02:44), and final source/evidence audit (02:52).
- **Gates (all exit 0, offline, TEMP/TMP inside workspace):** `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --offline -- -D warnings`; `cargo test --workspace --offline` with 36 result sections and **1174 passed / 0 failed / 0 ignored** (dx-input 35 unit + 16 loopback); `cargo xtask check`. Python: `tests/test_touch_stage6.py` 27 tests OK (25.582 s); `old_reference.py` 45 passed / 0 failed (the task brief said 40/40; current script has 45 checks); `e2e_touch.py --loopback-only` ok=true, 8/8 checks, record_count=12, oracle_count=12.
- **Independent probes (written by verifier, independent protocol/HMAC/CLI implementations):** `probe_input.py` 140/140 PASS across 20 scenarios covering CLI/help/usage errors, coordinate mapping (5 formula cases + 60-point CLI sweep + 600-point banker-rounding comparison), auth challenge/response vector, strict/compat/off modes, wrong/out-of-order proof rejection, rate limiting (5 failures/10 s, cooldown, sliding window, recovery), H5 takeover/old-EOF/stop/watchdog fixes, NOTICE strong typing, scroll/right-click/double-click records, record/null modes, bind/runtime errors, and 32-byte secret validation. `probe_session.py` 80/80 PASS across 8 scenarios covering `session --touch*` default off, record injection, runtime toggle off/on, strict auth, bind failure, summary/events/logs and usage errors. All 25 contract log literals were found in source and runtime logs were checked against actual probe/evidence outputs (Win32 SendInput rejected/swallowed branches and display-move sync log are source/unit-test only; see UNVERIFIED).
- **Code/API audit:** public API and re-exports match contract §2; `unsafe` exists only in `rust/dx-input/src/win32.rs` (19 occurrences, module allow); no new external crates (`dx-input` keeps only `dx-protocol` + `dx-core`; `Cargo.lock` adds only dx-app→dx-input); fmt/clippy/xtask clean; H5 fixes verified in loopback and tooling probes.
- **Real-device evidence audit (harness-generated on the same machine; verifier independently recomputed and reviewed raw files):** all five runs (`run1-record` 12/12, `run2-win32` 13/13, `run3-strict` 12/12, `run4-toggle` 15/15, `run5-disconnect` 14/14) and `loopback_check` (8/8) report `ok=true`; source/executable SHA equals the final candidate (run2 used a byte-identical Temp copy, `temp_copy=true`); script SHA `5326758F…D66C` is recorded in every run and matches the frozen `e2e_touch.py` (74,670 B). Raw `record.jsonl`/`events.jsonl` counts, coordinates, timestamps, tkinter events, logs, and expected-tick recomputation all match the reports; no false positives were found. A prior failed run2 on superseded `EB5350A4…` caused by concurrent external physical mouse activity is properly archived under `tools/tmp/stage6-touch/failed_attempts/run2-win32-0231/` and excluded from final evidence.
- **Findings:** one historical BLOCKER (already fixed): the final-candidate build initially failed `cargo test`/`xtask check` because `dx-core/tests/stage1_contract.rs` still asserted `STAGE == 5`; lead changed the test assertion to 6 / `input-touch` at 02:39:24 (test-only, exe unchanged), and all gates passed on rerun. **Two MINOR:** (1) run5's drag sequence has a 10-tick (~0.39 px) MOVE overshoot beyond the harness's strict 4-tick box at sample #51, though the next tick returns to the exact endpoint and the hold-disconnect checks pass; run5 report lacks a full gesture-sequence check; recommend widening tolerance to ≥12 ticks and adding the check. (2) `input serve --double-click-ms` accepts explicit overrides outside 100..=1000 without clamping while help wording says 'clamped 100..=1000'; observed `--double-click-ms 1` exits 0. **OBS:** `touch.enabled` means 'ever enabled' (stays true after runtime toggle off, while `active=false`); startup enable logs listen before the control-enabled line and emits no `TouchChanged` event; usage-error JSON has no `command`; hidden compatibility options; old_reference has 45 checks rather than 40; win32 cursor check verifies cursor moved to last gesture point, not restored; report.logs is empty and real logs are in session_summary.json/stdout; Python test log has a non-failing ResourceWarning; `touch_20261219_024452` is a duplicate loopback pass; failed_attempts archive is outside evidence root.
- **GAP/UNVERIFIED:** host GUI/tray/control-window callers do not exist in the Rust CLI and `SessionHandle::release_input` is not exercised end-to-end (only `set_touch` via `--touch-toggle-at`; API/command handling verified by inspection and server release tests); real-device e2e was executed by the harness and reviewed, not replayed independently by the verifier; real Win32 SendInput failure/swallowed branches and real display-move sync log were not triggered (no real mouse injection/display mutation allowed); multi-touch gestures are loopback-only (adb limitation); old 2.4.9 APK compatibility is based on loopback simulation and harness old-client records; host has only one 2560x1600 monitor, so negative/multi-monitor coordinates were tested synthetically.
- **Scope/limits:** read-only verification; no implementation edits, no commits/push, no auto_release, no real mouse injection, no display/phone mutation by verifier. If the exe or stage-6 sources change after 02:52, this PASS must be re-verified against the new hashes. Full command logs, source hashes, probe scripts/outputs, and raw evidence audits are in `tools/tmp/stage6-verify/`; evidence is in `tools/tmp/stage6-touch/evidence/`.

## 11. 证据索引

- 门禁原始日志：`tools/tmp/stage6-verify/gates_final/{summary.txt,fmt.log,clippy.log,test.log,xtask.log,git_*.txt,git_diff.patch,exe.txt,source_inventory.txt,py_*.log}`。
- 独立探针：`tools/tmp/stage6-verify/probes/{probe_input.py,probe_session.py}`；输出 `tools/tmp/stage6-verify/probes_out/`（`probe_input_final.log`、`session_probe_final.log`、各场景 stdout/stderr/record 文件、JSON 结果）。
- 最终审计：`tools/tmp/stage6-verify/{final_checks.txt,check_final.py,evidence_final_summary.txt,evidence_final_logs.txt,evidence_final_raw_audit.txt,audit_final_evidence.py,audit_logs.py,audit_final_raw.py}`。
- 真机证据：`tools/tmp/stage6-touch/evidence/{loopback_check,run1-record,run2-win32,run3-strict,run4-toggle,run5-disconnect,touch_20261219_024452}/`；干扰存档 `tools/tmp/stage6-touch/failed_attempts/run2-win32-0231/`。
- 早期门禁/历史记录：`tools/tmp/stage6-verify/NOTES.md`、`NOTES_2.md`、`gates/`（初始候选阶段）等。

## 12. 发布版本 bump 核对（3.0.0-beta.7）

**结论：PASS（仅版本字符串 bump，阶段 6 验收对象与结论不变）。** 本节为 2026-12-19 03:08–03:22 的发布前追加核对：lead 将版本号从 `3.0.0-beta.6` bump 到 `3.0.0-beta.7` 以产出发布物；本节核对 bump 前后仅版本相关常量变化、独立复跑门禁与 Python 测试、并核验发布产物哈希。阶段 6 的功能 PASS 仍对应第 1 节冻结对象 `D9875156…`（beta.6 标签），其保留副本位于 `tools/tmp/stage6-release/dx-app-debug-D9875156.exe` 与 `tools/tmp/stage6-verify/gates_beta7/dx-app-debug-D9875156-before-gates.exe`（SHA256 均为 `D9875156FA8F3A642EA14B33D56E880BF4E82F8DF8B5822E7869E63D916C9FB3`，5,221,888 B，mtime 2026-12-19 02:36:16，`--version` 仍为 `DroidExtend 3.0.0-beta.6 (stage 6: input-touch)`）。

### 12.1 冻结快照与 bump 差异核对

- **快照（bump 前）**：`tools/tmp/stage6-verify/release_bump/beta6_frozen/`（03:08:59 抓取，含 `fingerprint.json`、`file_hashes.txt`（194 文件 SHA256/大小/mtime）、`git_status.txt`、`git_diff.patch`（109,268 B）、`git_diff_stat.txt`、`git_untracked.txt`、`version_occurrences.txt` 与 `files/<相对路径>` 源码副本；覆盖全部 git modified/untracked 文件、11 个 bump 目标、20 个阶段 6 关键文件及 `tools/installer/DroidExtend.iss`）。快照时 HEAD 为 `16943ffea2a7da98182475d05e0c19c2ff7839c6`（branch `rust-rewrite`），尚未提交阶段 6 改动。
- **差异核对（`release_bump/compare_bump.py` → `compare_beta7_0317.txt`，03:17 采集）**：快照后源码/受控文件中共 13 个变化 = 11 个 bump 目标 + `CHANGELOG.en.md` + `开发日志.md`（后两者为发布文档改动，非代码）。
- **11 个 bump 目标逐文件归一化 diff**（将 `3.0.0-beta.6`→`3.0.0-beta.7`、`beta.6`→`beta.7` 归一后比对）：`host/version.py`（`APP_VERSION="3.0.0-beta.7"`，`APP_DATE` 2026-12-18→2026-12-19）、`tools/installer/DroidExtend.iss`（`#define AppVer "3.0.0-beta.7"`）、`android/AndroidManifest.xml`（`versionCode 71→72`、`versionName="3.0.0-beta.7"`）、`rust/Cargo.toml`（`version="3.0.0-beta.7"`）、`rust/Cargo.lock`（11 处 `version="3.0.0-beta.6"`→beta.7，依赖图无新增/删除包）、`rust/dx-core/src/version.rs`（单测 `parse("3.0.0-beta.7")` 与 `current.pre == "beta.7"`）、`rust/dx-core/tests/stage1_contract.rs`（2 处 beta.7；`STAGE == 6` / `"input-touch"` 不变）、`rust/dx-device/tests/stage2_contract.rs`（1 处 beta.7）、`rust/dx-device/src/apk/tests.rs`（2 处 beta.7，`Some(71)`→`Some(72)`）、`tests/test_rust_device_interop.py`（`(72, "3.0.0-beta.7")`）——以上 10 项归一化后仅版本/版本码字面量变化（`NORMALIZED_VERSION_ONLY=YES`）。
- **唯一非纯版本改动（OBS-B1）**：`tests/test_rust_settings_interop.py:72` 的测试内回退值由 `return "3.0.0-beta.6", 5, "media-capture"` 改为 `return "3.0.0-beta.7", 6, "input-touch"`。这是仅在该测试未找到二进制时使用的 fallback（只要能解析到 dx-app 二进制就不生效），同步了阶段号 5→6 与阶段名，**不是运行时代码，也不是 Rust 逻辑/协议/CLI 变化**；超出字面“仅版本字符串”范围但属于测试坏味道修正，判为 OBS（非 BLOCKER/MAJOR），不建议为此阻塞发布。建议后续将 fallback 与 `dx_core::STAGE` 常量解耦或加注释说明。
- **阶段 6 核心文件未被 bump 触碰**：`dx-app/{Cargo.toml,src/cli.rs,src/cli/input.rs,src/cli/session.rs}`、`dx-core/src/lib.rs`、`dx-input/{Cargo.toml,src/auth.rs,src/injector.rs,src/lib.rs,src/server.rs,src/types.rs,src/win32.rs,tests/loopback.rs}`、`dx-session/{src/session.rs,tests/session_behavior.rs,tests/stage3_contract.rs}`、`tests/test_touch_stage6.py` 与快照逐字节一致（`STAGE6_CORE_FILES=UNCHANGED`）。
- **残余扫描**：在 `host/`、`tools/installer/`、`android/`、`rust/`、`tests/`（排除 docs）扫描 `beta.6`/`3.0.0-beta.6` 命中 0（`residual_beta6_hits=0`）；`dx-core::VERSION` 单测与 `--version` 已随 bump 更新。
- **与 lead 冻结材料对照**：`tools/tmp/stage6-release/bump-edited.json` 列出的 11 个文件与 verifier 独立 diff 的 11 个 bump 目标一致；`freeze-source-hashes.txt` 中 29 个非 tmp 文件哈希与 verifier 快照逐一相同（唯一列表差异为首行 UTF-8 BOM 的显示假差异；`rust/dx-core/src/settings.rs` 不在 verifier 快照范围，由 lead 材料覆盖）；`freeze-before-bump.patch`（249,158 B）与 `freeze-status.txt` 已留存。
- 说明：快照抓取后 `docs/ADR.md`、`docs/ADR.en.md` 有并发文档改动（不在 11 个 bump 目标、非代码/非版本常量），本核对不评价其内容；`CHANGELOG.en.md`、`开发日志.md` 的发布说明改动同样不在代码核对范围。

### 12.2 bump 后独立门禁复跑（`tools/tmp/stage6-verify/gates_beta7/`）

- 环境：Windows PowerShell 5.1；`PATH` 前置 `C:\Users\15530\.cargo\bin`；`TEMP=TMP=D:\dsh projects\droid-extend\rust\target\tmp\verify`；在 `rust/` 目录运行；`git` 使用 `D:\dsh projects\.tools\git\cmd\git.exe`。
- 时间：2026-12-19 03:17:36.96 → 03:18:42.40（`gates_beta7/summary.txt`）。结果**全部 exit 0**：
  - `cargo fmt --all --check`：exit 0（958 ms，空输出）；
  - `cargo clippy --workspace --all-targets --offline -- -D warnings`：exit 0（5,044 ms）；
  - `cargo test --workspace --offline`：exit 0（35,113 ms），**36 个测试段、1174 passed / 0 failed / 0 ignored**（逐 suite 计数与 02:43 冻结候选完全一致：dx-app lib 107 / main 0 / stage3_cli 9 / stage4_cli 10 / stage5_gap03_cli 15；dx-core 132+48；dx-device 252+74；dx-display 66；dx-input 35+16；dx-media 115；dx-protocol 3/53/18/20/8/9；dx-session 80/17/6/59；dx-shell 3；dx-update 3；xtask 16；doctests 0×10）；
  - `cargo xtask check`：exit 0（22,636 ms），末尾 `Result: PASS - 36 suites; 1174 passed; 0 failed; 0 ignored`；
  - 版本输出：`dx-app.exe --version` → `DroidExtend 3.0.0-beta.7 (stage 6: input-touch)`；`--version --json` 的 `stage=6`、`stage_name="input-touch"`、`version="3.0.0-beta.7"`（`gates_beta7/version_outputs.txt`）。
- **注意（debug 构建目标被重建）**：上述 cargo 门禁在 bump 后源码上重建了 debug 目标，`rust/target/debug/dx-app.exe` 现为 beta.7 debug 构建（5,213,184 B，mtime 03:17:55，SHA256 `29CB02EC0F3990C9DD1E200BF35A630CC57A2A5222435DD7874002B05A9353C3`），已不同于第 1 节验收对象 `D9875156…`；后者由 `tools/tmp/stage6-release/dx-app-debug-D9875156.exe` 与 `gates_beta7/dx-app-debug-D9875156-before-gates.exe` 完整保留（同一哈希）。本报告第 1–11 节的所有阶段 6 结论绑定 `D9875156…`；beta.7 debug/release 仅用于版本 bump 后门禁/Python 复跑，不重做真机 e2e（运行期逻辑与 beta.6 逐字节相同）。
- 说明：本次 bump 后 `gates_beta7` 的 `git status` 中新增的修改均属 bump 目标/发布文档（`host/version.py`、`tools/installer/DroidExtend.iss`、`android/AndroidManifest.xml`、`rust/Cargo.toml`、`rust/Cargo.lock`、`rust/dx-core/src/version.rs`、`rust/dx-core/tests/stage1_contract.rs`、`rust/dx-device/{src/apk/tests.rs,tests/stage2_contract.rs}`、`tests/test_rust_settings_interop.py`、`tests/test_rust_device_interop.py` 等），无阶段 6 实现代码变化。

### 12.3 beta.7 发布产物与 Python 复跑

| 产物 | 字节 | mtime (+08:00) | SHA256 | 核验 |
|---|---:|---|---|---|
| `dist/dx-app-3.0.0-beta.7.exe` | 3,251,712 | 03:15:18 | `E2AD969F2467649C3F11E8DF44A94F4CD102B2B81EB69F42263404CD3097D6E3` | `--version` = `DroidExtend 3.0.0-beta.7 (stage 6: input-touch)`；`--version --json` ok=true, stage=6, stage_name=input-touch |
| `dist/DroidExtend-Setup-3.0.0-beta.7.exe` | 41,529,373 | 03:16:01 | `FB501D9508A47559061C97A7C35F72FC907B3B018671FC62ECD1B704CB27A80D` | 文件存在、大小/哈希记录 |
| `dist/DroidExtend.apk` | 153,891 | 03:15:23 | `7152853C80D400D5C81C8014CEC7D14222CF449682CF36EFE8EE935F5C823074` | `host/apkver.read_apk_version` → `(72, "3.0.0-beta.7")` |
| 仓库根 `DroidExtend.exe` | 6,256,705 | 03:15:40 | `B7597F4CA131EDABBC460C677B3B65D1E62F7831B6BCCEA7B93695F1E508FBBB` | 文件存在、大小/哈希记录 |
| `tools/tmp/stage6-release/dx-app-debug-D9875156.exe` | 5,221,888 | 02:36:16 | `D9875156FA8F3A642EA14B33D56E880BF4E82F8DF8B5822E7869E63D916C9FB3` | 冻结验收对象副本，`--version` = beta.6 |

- 产物哈希核验脚本与输出：`tools/tmp/stage6-verify/release_bump/check_artifacts.py`、`release_artifact_check.json`；以上大小/SHA256 为 verifier 独立读取 `dist/`、仓库根与 `tools/tmp/stage6-release/` 计算的结果，与 lead `bump-build.log` 记录（release exe 3,251,712 B、APK 153,891 B、Setup 41,529,373 B、根 DroidExtend.exe 6,256,705 B）一致。`dist/notes-3.0.0-beta.7.release.md` 25,614 B（SHA256 `3860E16E…257B`）为发布说明，不在本核对范围。
- **Python 复跑（对 release 副本进行）**：将 `dist/dx-app-3.0.0-beta.7.exe` 复制到 `tools/tmp/stage6-verify/release_beta7/dx-app-3.0.0-beta.7.exe`（副本 SHA256 与上表一致，`release_copy_sha.txt`），设 `DX_APP_EXE` 指向该副本、`TEMP/TMP` 在工作区内，脚本 `release_beta7/run_py_beta7.ps1` 逐项运行并全部 exit 0（`release_beta7/summary.txt`：`test_touch_stage6=0 old_reference=0 e2e_loopback=0`）：
  - `tests/test_touch_stage6.py`：`Ran 27 tests in 25.491s` / `OK`（日志 UTF-16LE，含非失败 `ResourceWarning`/PowerShell `NativeCommandError` 噪声，见 OBS-7）；
  - `tools/tmp/stage6-touch/old_reference.py`：`old_reference baseline: 45 passed, 0 failed`；
  - `tools/tmp/stage6-touch/e2e_touch.py --loopback-only --run verify-loopback-beta7 --evidence-dir release_beta7/evidence_loopback`：`ok=true`，8/8 checks PASS（12 条 record 与 oracle 完全一致，stats events=8/received=8/merged=0/double_clicks=0/notices=1；多指真机仍 UNVERIFIED）。
- **关于 beta.7 的未完成验证（如实记录）**：未在 beta.7 上重跑真机 e2e（run1–run5 证据绑定 beta.6 标签的 `D9875156…`；bump 未改任何阶段 6 实现/测试代码，且 release 与 debug 构建用同一源码）；Setup 安装流程、签名/公证、`auto_release` 与发布上传不在 verifier 只读范围（未执行）；beta.7 debug 目标已重建，若后续仍需引用 debug exe 请使用下节记录的新哈希 `29CB02EC…` 或保留的 `D9875156…` 副本。

### 12.4 发布 bump 结论

- **PASS**：bump 后源码仅 11 个版本相关文件（其中 10 个纯版本/版本码字面量，1 个 test-only fallback 同步 stage 值，OBS-B1）加 2 个发布文档变化；阶段 6 实现代码逐字节未变；独立 fmt/clippy/test/xtask 全绿（36 段 1174/0/0）；release 副本上 27 tests + 45 oracle + loopback 8/8 全过；发布产物与 lead 记录一致。
- 第 7 节问题清单（MINOR-1、MINOR-2、OBS-1..8、GAP/UNVERIFIED）不变，bump 未处理也未加重其中任何一项；新增 **OBS-B1**（`tests/test_rust_settings_interop.py` fallback stage 值同步）与 **OBS-B2**（debug 目标被门禁重建为 beta.7 `29CB02EC…`，冻结验收对象以 D9875156 副本为准）。
- 本节证据位置：`tools/tmp/stage6-verify/release_bump/{beta6_frozen/,compare_bump.py,compare_beta7_0317.txt,release_artifact_check.json,check_artifacts.py,report_hash_before_addendum.txt}`、`tools/tmp/stage6-verify/gates_beta7/`、`tools/tmp/stage6-verify/release_beta7/`，以及 `tools/tmp/stage6-release/{bump-edited.json,freeze-source-hashes.txt,freeze-before-bump.patch,dx-app-debug-D9875156.exe}`。

### English Addendum — Release version bump (3.0.0-beta.7)

**Verdict: PASS (version-string bump only; Stage 6 acceptance object and conclusions unchanged).** After the Stage 6 PASS on the beta.6-labelled debug artifact `D9875156…` (5,221,888 B, 2026-12-19 02:36:16, preserved at `tools/tmp/stage6-release/dx-app-debug-D9875156.exe` and `tools/tmp/stage6-verify/gates_beta7/dx-app-debug-D9875156-before-gates.exe`), the release bump to `3.0.0-beta.7` was verified against a pre-bump snapshot (`tools/tmp/stage6-verify/release_bump/beta6_frozen/`, 194 files with hashes, git diff/status, source copies). Diffing the snapshot against the post-bump tree shows 13 changed files: the 11 declared bump targets plus `CHANGELOG.en.md` and `开发日志.md` (release docs). Ten targets are pure version/version-code literal changes after normalization (`host/version.py` incl. `APP_DATE` 2026-12-19, `tools/installer/DroidExtend.iss`, `android/AndroidManifest.xml` versionCode 72, `rust/Cargo.toml`, `rust/Cargo.lock` 11 occurrences, `rust/dx-core/src/version.rs`, `dx-core/tests/stage1_contract.rs` with STAGE=6/input-touch unchanged, `dx-device/tests/stage2_contract.rs`, `dx-device/src/apk/tests.rs` Some(72), `tests/test_rust_device_interop.py`). **OBS-B1:** `tests/test_rust_settings_interop.py:72` also changed its test-only fallback from `("3.0.0-beta.6", 5, "media-capture")` to `("3.0.0-beta.7", 6, "input-touch")`; this is not runtime code or Rust logic and does not block release. All Stage 6 core files are byte-identical to the snapshot; residual `beta.6` scan in source/tests/config returns 0 hits; lead's `bump-edited.json` and `freeze-source-hashes.txt` agree with the verifier's snapshot (the only list mismatch is a UTF-8 BOM display artifact). Independent post-bump gates (`tools/tmp/stage6-verify/gates_beta7/`, 03:17:36–03:18:42) all exit 0: fmt; clippy `-D warnings`; `cargo test --workspace --offline` = **36 suites, 1174 passed / 0 failed / 0 ignored**; `xtask check` PASS; `--version` = `DroidExtend 3.0.0-beta.7 (stage 6: input-touch)`. **OBS-B2:** those gates rebuilt the debug target, so `rust/target/debug/dx-app.exe` is now the beta.7 debug build `29CB02EC0F3990C9DD1E200BF35A630CC57A2A5222435DD7874002B05A9353C3` (5,213,184 B, 03:17:55); the frozen acceptance artifact remains the preserved `D9875156…` copy. Release artifacts were independently hashed (`release_bump/release_artifact_check.json`): `dist/dx-app-3.0.0-beta.7.exe` 3,251,712 B `E2AD969F2467649C3F11E8DF44A94F4CD102B2B81EB69F42263404CD3097D6E3` (`--version --json`: ok=true, stage=6, stage_name=input-touch, version=3.0.0-beta.7); `dist/DroidExtend-Setup-3.0.0-beta.7.exe` 41,529,373 B `FB501D9508A47559061C97A7C35F72FC907B3B018671FC62ECD1B704CB27A80D`; `dist/DroidExtend.apk` 153,891 B `7152853C80D400D5C81C8014CEC7D14222CF449682CF36EFE8EE935F5C823074` with APK version `(72, "3.0.0-beta.7")`; root `DroidExtend.exe` 6,256,705 B `B7597F4CA131EDABBC460C677B3B65D1E62F7831B6BCCEA7B93695F1E508FBBB`. Python reruns against a byte-identical copy of the release exe (`tools/tmp/stage6-verify/release_beta7/`) all exit 0: `tests/test_touch_stage6.py` 27 tests OK (25.491 s), `old_reference.py` 45 passed / 0 failed, `e2e_touch.py --loopback-only` ok=true 8/8 checks (12 records match oracle). Real-device e2e was not re-run on beta.7 (evidence remains bound to the beta.6-labelled `D9875156…`; no Stage 6 implementation/test code changed in the bump). Installer execution, signing, auto_release and publishing are outside the verifier's read-only scope. Section 7 findings are unchanged; new observations are OBS-B1 and OBS-B2.
