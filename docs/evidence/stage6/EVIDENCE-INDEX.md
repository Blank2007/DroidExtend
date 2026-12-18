# 阶段 6 证据索引（输入与触摸移植：dx-input、dx-session 触摸集成与 dx-app input CLI）

- 生成时间：2026-12-19 04:25:47 +0800（Asia/Shanghai）；本文件由 `tools/tmp/stage6-release/build_evidence_index.py` 生成，所有 SHA256 为生成时实测。
- 仓库：`D:\dsh projects\droid-extend`，分支 `rust-rewrite`，HEAD `a45d1f1027b0`（索引生成时工作树 HEAD（发布提交 + 收尾提交））；3.0.0-beta.7 发布提交 `ed2ea3f314db`（tag `v3.0.0-beta.7`，tag 不移动）。
- 文件数：176（不含本索引）；总大小：7,352,257 字节。
- 验收报告：[阶段6-输入与触摸.md](../../阶段6-输入与触摸.md) / [STAGE6_INPUT_AND_TOUCH.en.md](../../STAGE6_INPUT_AND_TOUCH.en.md)；独立验证报告：[verifier-report.md](verifier-report.md)。

## 1. 身份与结论

| 对象 | 大小 | SHA256 | 说明 |
|---|---:|---|---|
| debug `dx-app.exe`（阶段6冻结候选） | 5,221,888 | `D9875156FA8F3A642EA14B33D56E880BF4E82F8DF8B5822E7869E63D916C9FB3` | mtime 2026-12-19 02:36:16；`--version` = `DroidExtend 3.0.0-beta.6 (stage 6: input-touch)`；02:43–02:52 复核期间未变化；候选副本 `tools/tmp/stage6-release/dx-app-debug-D9875156.exe`（bump 后独立门禁重建的 `rust/target/debug/dx-app.exe` 为 3.0.0-beta.7 / `29CB02EC…`，不作为候选） |
| `dx-app-3.0.0-beta.7.exe` | 3,251,712 | `E2AD969F2467649C3F11E8DF44A94F4CD102B2B81EB69F42263404CD3097D6E3` | release 构建（mtime 2026-12-19 03:15:18）；`--version` = `DroidExtend 3.0.0-beta.7 (stage 6: input-touch)`；与发布资产一致 |
| `DroidExtend-Setup-3.0.0-beta.7.exe` | 41,529,373 | `FB501D9508A47559061C97A7C35F72FC907B3B018671FC62ECD1B704CB27A80D` | 安装包（Inno Setup，mtime 2026-12-19 03:16:01） |
| `DroidExtend.apk` | 153,891 | `7152853C80D400D5C81C8014CEC7D14222CF449682CF36EFE8EE935F5C823074` | APK（mtime 2026-12-19 03:15:23） |
| 独立验证报告 `verifier-report.md` | 62,641 | `e1d92d40f764616589cb80406dc9932a9e0e970ab2fda7b57b81ff0610d45e5c` | 结论 **PASS**（阶段6冻结边界内）；无未关闭 BLOCKER/MAJOR；历史 BLOCKER B-1 已关闭；2 MINOR（测试/帮助文本层面，不阻塞验收） |

结论摘要：最终候选 debug `dx-app.exe`（`D9875156…`）在冻结契约边界内通过独立验证。门禁：`cargo fmt --all --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test --workspace --offline`（**1174 passed / 0 failed / 0 ignored**，36 个 test-result 段，36 个 suite/target 段）与 `cargo xtask check` 全部 exit 0；Python `tests/test_touch_stage6.py` **27 tests OK**；`old_reference.py` **45/45 passed**；`e2e_touch.py --loopback-only` **8/8 checks**（ok=true）；独立探针 `probe_input.py` **140/140 PASS**（20 个场景）、`probe_session.py` **80/80 PASS**（8 个场景）。

## 2. 真机运行证据（`e2e/`；lead harness 采集，verifier 独立复核原始文件）

| 目录 | 目的 / 构建 | 关键结果 |
|---|---|---|
| `e2e/run1-record/` | record 模式，真实手机 adb 手势，无 win32 注入；最终候选 D9875156 + 冻结脚本 `5326758f…` | **12/12**；record 61 行（MOVE 49、LEFTDOWN 5、LEFTUP 5、RIGHTDOWN 1、RIGHTUP 1）；events=0；4 个手势序列匹配；touch 快照 clients=2、events=49、received=49、legacy=1、double_clicks=1、active=false；session rc=0，elapsed 16,036 ms，frames 1,672 |
| `e2e/run2-win32/` | win32 模式，真实手机手势注入 tkinter 测试窗口；**Temp 同字节副本**（`temp_copy=true`，源 exe 与 exec SHA 均为 D9875156） | **13/13**；tkinter 收到 press=6、release=6、motion=42；tap=749,449；double press=623,399（gap 102.3 ms）；drag 539,349→960,549；long-press 左 press/release + 右 click 876,499；光标移到 (876,499) 与期望差 ≤3 px；session rc=0 |
| `e2e/run3-strict/` | strict 模式，真实手机**旧 APK 客户端** rapid taps（22 次），record 模式验证无注入；D9875156 | **12/12**；record=0、events=0；auth=strict、clients=7、rejected_auth=6、authenticated=0、legacy=0；日志恰好 5 条 `触摸认证失败` + 1 条 `触摸认证失败次数过多，暂停接受连接 10 秒`；冷却期第 7 连接无 challenge/无日志；session rc=0 |
| `e2e/run4-toggle/` | record 模式，`--touch-toggle-at 12.0` 开→关；D9875156 | **15/15**；toggle 前 tap 产生 4 条 record `[MOVE(0xC001), LEFTDOWN(2), MOVE(0xC001), LEFTUP(4)]`；toggle 后 double/drag/long_press 不再产生 record；日志含 `touch toggle at 12.000s: touch off`、`触摸通道已断开`、`触摸通道已停止`、`触摸控制已关闭（画面照旧，手机上的触摸不再控制电脑）`；summary events 含 `touch_changed` at_ms=12056 enabled=false；session rc=0 |
| `e2e/run5-disconnect/` | record 模式，真实设备 motionevent DOWN 后 force-stop，测试 host EOF 释放；D9875156 | **14/14**；record 64 行：前 61 条为 4 个手势，随后 3 条为 hold MOVE(19195,18423)/LEFTDOWN/LEFTUP（最后 LEFTUP 紧邻 LEFTDOWN 之前无设备 UP）；日志 `触摸手势已被重置（手机断开）` 一次、`触摸通道已断开`；force-stop 延迟 154.5 ms；touch active_client=null；session rc=0 |
| `e2e/loopback_check/` | `e2e_touch.py --loopback-only` 冻结脚本（script_sha `5326758f…`） | **8/8** checks；ok=true；record_count=12、oracle_count=12 |
| `e2e/extra-loopback-024452/` | 同一冻结脚本的额外 loopback 复跑（touch_20261219_024452） | **8/8** checks；ok=true（OBS-8 记录为重复通过） |
| `e2e/failed_attempts/run2-win32-0231/` | **历史失败尝试存档**：旧候选 EB5350A4 的 run2（3 个 checks 失败：gesture_tap/gesture_double_tap/cursor_moved_by_injection），原因为验证期间外部物理鼠标/输入并发干扰（events.jsonl 可见 press 后 0.3–3 ms 出现窗口外 leave/enter 抖动）；**不计入 PASS 证据** | 最终 run2 在 D9875156 上光标静置后 **13/13** 通过；该存档用于透明追溯 |

每个运行目录含 `report.json`、`session_summary.json`、`session_stdout.txt`、`session_stderr.txt`、`window_stdout.txt`、`window_stderr.txt`、`adb_log.jsonl`、`desktop.json`，record 模式另含 `record.jsonl`，toggle/win32 场景含 `events.jsonl`，部分含 `trace.jsonl`。全部 5 个正式 run 的 `report.json` 均 `ok=true`，`dx_app_info.sha256 == dx_app_info.exec_sha256 == d9875156…`，`script_sha256 == 5326758f…`，report/record/event 计数与原始文件一致。

## 3. 探针证据（`probes/`；verifier 独立实现）

- `probes/probe_input.py`：**140/140 PASS**，20 个场景（`static_cli`、`map_and_desktop`、`auth_vector_cli`、`source_literals`、`s1_basic_record_off`、`s1b_null_nonjson`、`s2_notices`、`s3_double_click`、`s4_strict_auth_success`、`s5_strict_bad_proof`、`s6_strict_legacy_and_order`、`s7_rate_limit_default_and_cooldown`、`s8_rate_limit_recovery_and_window`、`s9_compat_legacy`、`s10_takeover_and_old_eof`、`s11_watchdog_release`、`s12_stop_with_held_and_teardown`、`s13_scroll_and_click`、`s14_bind_failure_and_runtime_error`、`s15_secret_length_and_empty`），覆盖 CLI/帮助/用法错误、坐标映射（5 公式 + 60 点 CLI 扫描 + 600 点银行家舍入对照）、认证向量、strict/compat/off、错误/乱序 proof 拒绝、限流（5 次/10 s、冷却 10 s、滑动窗口、恢复）、接管/旧 EOF/停止/看门狗、NOTICE 强类型、滚动/右键/双击记录、record/null、绑定/运行错误、32 字节 secret 校验。
- `probes/probe_session.py`：**80/80 PASS**，8 个场景（`s8_session_help`、`s1_default_off`、`s2_on_record_off`、`s3_toggle_off`、`s4_toggle_on`、`s5_strict_auth`、`s6_bind_failure`、`s7_usage_errors`），覆盖 `session --touch*` 默认 off、record 注入、运行时 toggle 开/关、strict 认证、bind 失败、summary/events/日志与用法错误。
- `probes/out/`：探针原始输出（`input_probe_results.json`、`session_probe_results.json`、`probe_input_final.log`、`session_probe_final.log`、`input_help.txt`、`sess_help.txt`、各场景 stdout/stderr 与 record JSONL）。`probes/replay_stage3.bin` 为 29 字节协议向量。

## 4. 门禁与独立验证（`gates/`、`audit/`）

- `gates/`：verifier 在最终候选 D9875156 上 02:43:02–02:43:47 复跑的原始日志（`gates_final` 副本）：`cargo fmt --all --check` exit 0（839 ms）、`cargo clippy --workspace --all-targets --offline -- -D warnings` exit 0（314 ms）、`cargo test --workspace --offline` exit 0（21813 ms，**36 个 test-result 段，1174 passed / 0 failed / 0 ignored**，其中 dx-input 35 unit + 16 loopback）、`cargo xtask check` exit 0（21554 ms）。所有门禁在离线模式、TEMP/TMP 指向工作区（`tools/tmp`）下执行。
- Python 门禁（`gates/py_*.log`）：`tests/test_touch_stage6.py` **27 tests OK**（25.582 s）；`tools/tmp/stage6-touch/old_reference.py` **45 passed, 0 failed**（任务说明曾写 40/40，当前脚本为 45 项，见 OBS-4）；`e2e_touch.py --loopback-only` **8/8 checks**（ok=true，record_count=12，oracle_count=12）。
- `gates/git_head.txt`（门禁时 HEAD `16943ffe…`）、`gates/git_diff.patch`（阶段6改动 diff）、`gates/git_diff_stat.txt`、`gates/git_status_branch.txt`、`gates/source_inventory.txt`、`gates/run_gates.ps1`。
- **stage1_contract B-1 关闭记录**：最终候选 D9875156 首次门禁（02:38）时 `rust/dx-core/tests/stage1_contract.rs` 仍断言 `dx_core::STAGE == 5`（实际 `STAGE=6`），导致 `cargo test --workspace --offline` 与 `cargo xtask check` exit 101；lead 于 02:39:24 仅修改测试断言为 6 / `input-touch`（exe 未重建，仍为 D9875156），02:43 全量复跑全部 exit 0。`verifier-report.md` §7 已记录为已关闭 BLOCKER。
- `audit/`：verifier 的最终 audit 脚本与输出（`final_checks.txt`、`evidence_final_summary.txt`、`evidence_final_logs.txt`、`evidence_final_raw_audit.txt`、`audit_final_evidence.py`、`audit_logs.py`、`audit_final_raw.py`、`check_final.py`、`summarize_evidence.py`）。
- `verifier-report.md`（stage6-verifier）：独立验证报告，结论 **PASS**（限冻结边界）；问题清单：未关闭 BLOCKER/MAJOR 为 0，历史 B-1 已关闭；2 MINOR（run5 drag 10-tick ~0.39 px 过冲；`--double-click-ms` 显式 override 未 clamp）；OBS-1..8；GAP/UNVERIFIED 如实记录（真机 e2e 由 harness 同机执行，verifier 未独立重放真机注入）。

## 5. 阶段 6 范围与独有证据

- **范围**：`rust/dx-input`（认证、映射、注入器、TCP 服务、Win32/record/null 注入）新 crate；`rust/dx-session` 触摸集成（`--touch*`、`SessionHandle::set_touch`/`release_input`、summary `touch` 快照）；`rust/dx-app` 新增 `input` CLI（`serve`/`map`/`desktop`/`auth-vector`/`help`）与 `session run --touch*`；`rust/dx-core` STAGE=6。
- **触摸认证 strict/compat/off**：AUTH 记录 `action=7`（9 字节 challenge，`x=0xA001, y=1`），默认 secret `00..1f`、nonce `0x11223344` 时 `input auth-vector` 输出 message `44726f6964457874656e6420746f756368206175746820763144332211`、HMAC `f1025801822045d2e282f36783648e02b996c33ae82e92ef8d58d3dacc8d234f`、proof `f1025801822045d2e282f36783648e02`、challenge `0701a0010044332211`、4 个响应 `0701a10100f1025801 / 0702a10100822045d2 / 0703a10100e282f367 / 0704a1010083648e02`；strict 正确 proof 可发送并记录，错误 proof/旧客户端首条非 AUTH/乱序/缺失响应被拒并记 `触摸认证失败`、`rejected_auth` 递增；compat 旧客户端放行且 `旧版手机客户端（未认证）已连接` 仅记一次；off 无挑战直接处理。
- **限流**：默认 10 s 内 ≥5 次失败后记 `触摸认证失败次数过多，暂停接受连接 10 秒` 一次；冷却期第 6 连接立即关闭（无 challenge、`rejected_auth=6`）；短窗口/短冷却/阈值=2 验证冷却后恢复与滑动窗口过期。
- **坐标映射与 record**：`input map`/`input desktop`/`input auth-vector` JSON 与文本输出；record 模式写入 InjectRecord JSONL（flags MOVE|ABSOLUTE|VIRTUALDESK=0xC001、LEFTDOWN=2、LEFTUP=4、右键 8/0x10、WHEEL=0x0800、HWHEEL=0x1000；滚动 40 单位 → 120 delta，垂直优先）；run1/run4/run5 的 `record.jsonl` 为真机记录。
- **接管、看门狗、停止与断开释放**：单活动连接接管（`触摸手势已被重置（新连接接管）`、`触摸通道已断开`/`触摸通道已连接`，旧连接 EOF 不释放新连接按住状态，H5）；看门狗默认 2 s 检查、30 s 无动作释放（`手机长时间没有动作`），按住滚动超时 `按住超过 30 秒没有动作`；`stop()` 释放（`触摸服务已停止`）并关闭监听与已接受连接；断开释放（`手机断开`，run5 真机 force-stop 验证）。
- **手势与 NOTICE**：双击（double_click_ms 窗口与 slop，UP 用首击坐标，`double_clicks=1`）、拖动、长按（右 click 8/0x10 间隔 20 ms）、双指滚动；NOTICE 强类型 1=ScreenOff/2=ScreenOn/3=AppGone/其他=Other(code)，消息由 `notice_text(code)` 生成并回调；chunk 拆分/多记录/断开丢弃半条记录；`--secret` 严格 32 字节。
- **session 集成**：`session run --touch on|off --touch-port <N> --touch-rect --touch-device --touch-toggle-at --touch-inject --touch-record`；默认 off；summary 含 `touch` 对象（enabled/active/port/auth/计数/active_client）；run4 验证运行时 toggle 与 `touch_changed` 事件；`probe_session.py` 80/80。

## 6. 发布与收尾（`release/`，发布后归档）

- `release/` 已归档文件：`release/auto-release-3.0.0-beta.7.json`（1,315 B）、`release/build-facts.json`（1,153 B）、`release/github-actions-rust-ci-a45d1f1.json`（1,864 B）、`release/github-actions-rust-ci-ed2ea3f.json`（1,864 B）、`release/post-release-verification.md`（27,043 B）。
- `release/auto-release-3.0.0-beta.7.json`：tag `v3.0.0-beta.7`，target_commitish `ed2ea3f314dbbb98aafdecfbf13263257826ce6e`，prerelease=True，3 行 beta 警告=3，资产 6 个，latest=`v2.4.9`，checked_at `2026-12-19T03:50:46+08:00`；资产：DroidExtend-Setup-3.0.0-beta.7.exe(41,529,373 B)、DroidExtend.apk(153,891 B)、Stage6-AcceptanceReport-zh.md(44,891 B)、Stage6-AcceptanceReport-en.md(47,543 B)、Stage6-Evidence-and-Rust-Input.zip(3,691,230 B)、dx-app-3.0.0-beta.7.exe(3,251,712 B)。
- `release/build-facts.json`：built_at `2026-12-19 03:23:48 +0800`；release `dx-app-3.0.0-beta.7.exe` = 3,251,712 B / `E2AD969F2467649C3F11E8DF44A94F4CD102B2B81EB69F42263404CD3097D6E3`（与 zip `bin/` 一致）；Setup = 41,529,373 B / `FB501D9508A47559061C97A7C35F72FC907B3B018671FC62ECD1B704CB27A80D`；APK = 153,891 B / `7152853C80D400D5C81C8014CEC7D14222CF449682CF36EFE8EE935F5C823074`；`--version` = `DroidExtend 3.0.0-beta.7 (stage 6: input-touch)`；debug 候选 `debug_dx_app` = 5,221,888 B / `D9875156FA8F3A642EA14B33D56E880BF4E82F8DF8B5822E7869E63D916C9FB3`；Cargo.lock 4206 B / `4715018f7da9a2e3c153cf37cc08d9c364b3b5388cd49d32c4abcd6b0b53dc90`。
- `release/github-actions-rust-ci-a45d1f1.json`：Rust CI run 50379988809，event=push，head_sha=a45d1f1027b0a6f874c70d1f049ccb3c6402ca62，status=completed，conclusion=**success**，updated_at=2026-12-18T20:19:07Z，https://github.com/Blank2007/DroidExtend/actions/runs/50379988809。
- `release/github-actions-rust-ci-ed2ea3f.json`：Rust CI run 50375507171，event=push，head_sha=ed2ea3f314dbbb98aafdecfbf13263257826ce6e，status=completed，conclusion=**failure**，updated_at=2026-12-18T19:51:14Z，https://github.com/Blank2007/DroidExtend/actions/runs/50375507171。
- 发布流程顺序：release 构建产物（`dist/dx-app-3.0.0-beta.7.exe`、Setup、APK）→ `build_facts.py` → `build_zip.py`（发布前快照 zip，含 `bin/dx-app-3.0.0-beta.7.exe` 与 docs 报告/notes）→ `auto_release.py 3.0.0-beta.7 --no-build --notes dist/notes-3.0.0-beta.7.release.md --asset ...` → `post_release.py` → `build_evidence_index.py`。zip 为发布前快照；本索引与 `release/` 为发布后归档。

## 7. 完整文件清单（176 个，按路径排序）

| 路径 | 字节 | SHA256 |
|---|---:|---|
| `audit/audit_final_evidence.py` | 1,681 | `55bc533542ea7ea99172d27e85cdac244158016ad1943a682532201a82ad31a1` |
| `audit/audit_final_raw.py` | 7,649 | `d4a492e5720968016632f3f83e3df604458bea0401f506dc1d27abf22f0680da` |
| `audit/audit_logs.py` | 1,886 | `1574188fbe38f213979fc6e51decd83a9de0bd1579572bd3aba90a098038fda3` |
| `audit/check_final.py` | 6,215 | `9b19c877084d247a9f00e63dbc69259d537c6ec36d886a9205d1588d5ec25cfa` |
| `audit/evidence_final_logs.txt` | 63,844 | `9a8491f91c79fa280689415b59bea9f47daaf9c303a5cf3f6abf73daf1a32903` |
| `audit/evidence_final_raw_audit.txt` | 21,706 | `51d4b665a753e0213d64a2fa9a6b9684bd4d5e259658b5fce18e2ff034bb332d` |
| `audit/evidence_final_summary.txt` | 35,792 | `1ebbd360b4079a629165161adb0cc1a1af7edd7973b77fb625d37589e1a77cdd` |
| `audit/final_checks.txt` | 10,754 | `7bdbb74cfb7279f0ac677270c1de84b61db5937938f2d837f774f80a881c58c5` |
| `audit/summarize_evidence.py` | 1,388 | `c9347ea319564dd42b868dace575bd4db61a783d34507698596785298c594a17` |
| `e2e/extra-loopback-024452/desktop.json` | 230 | `37fd5c8f54b7f3fb9bd83313969d5a49e34b0ece75153889c563f702e3e61753` |
| `e2e/extra-loopback-024452/loopback_record.jsonl` | 492 | `41432f5ae68b733ce4f859bd858f9b384a05262fb99f50d31906c39f7196e31e` |
| `e2e/extra-loopback-024452/loopback_report.json` | 5,028 | `4e724796bd3bb526478927c5119e0d1e43cb1fe4e0d06d1724379ed193f45e79` |
| `e2e/extra-loopback-024452/loopback_stderr.txt` | 112 | `5ec68b996da37f6c38cd31ef1ee6f9d04ad442d0dd2419958d760079368d506a` |
| `e2e/extra-loopback-024452/loopback_stdout.txt` | 664 | `2eb129d65a41a1e2999857b1bf24613b72611f24051f653ed0ea2f3431a3849a` |
| `e2e/failed_attempts/run2-win32-0231/adb_log.jsonl` | 4,856 | `2e9bc478e8378346794ba7b76c576e6d4de1e2ea042e15938212fc541595e972` |
| `e2e/failed_attempts/run2-win32-0231/desktop.json` | 230 | `37fd5c8f54b7f3fb9bd83313969d5a49e34b0ece75153889c563f702e3e61753` |
| `e2e/failed_attempts/run2-win32-0231/events.jsonl` | 15,554 | `698043857cbfecd62acd50f50de1cc8a30e48208e405e577ff74db028415251e` |
| `e2e/failed_attempts/run2-win32-0231/report.json` | 15,615 | `4f8f76069b072e2a1c2720a317eb92e70e024c9899bb37c8616a046c1187894a` |
| `e2e/failed_attempts/run2-win32-0231/session_stderr.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `e2e/failed_attempts/run2-win32-0231/session_stdout.txt` | 6,564 | `e4a945e0b491cf5df39bdd90f329f48d4ad71ab018f927e6d57b081b4e010dd6` |
| `e2e/failed_attempts/run2-win32-0231/session_summary.json` | 6,764 | `18ecfbaee5fc39f07dfbde78f5844fa26d45c47fc8bf23e583f93a30670404ff` |
| `e2e/failed_attempts/run2-win32-0231/trace.jsonl` | 652,802 | `45b00015b554adf16bb3dab8224e06e313433a43107d678ab4131a20f47f0f59` |
| `e2e/failed_attempts/run2-win32-0231/window_stderr.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `e2e/failed_attempts/run2-win32-0231/window_stdout.txt` | 217 | `8cad0d252e2956d13b35f61aac02ab1afcae8c1ce3b9dd39eeb94138046ee00b` |
| `e2e/loopback_check/desktop.json` | 230 | `37fd5c8f54b7f3fb9bd83313969d5a49e34b0ece75153889c563f702e3e61753` |
| `e2e/loopback_check/loopback_record.jsonl` | 492 | `41432f5ae68b733ce4f859bd858f9b384a05262fb99f50d31906c39f7196e31e` |
| `e2e/loopback_check/loopback_report.json` | 5,021 | `e84c7d918623d265a895d24172ad00b7f26f1958951c90aeca4f5830f0fa68c1` |
| `e2e/loopback_check/loopback_stderr.txt` | 112 | `a7a69e9bb1a83fb0e52de264e46502e318a00e3620f9869d89761690436ccd99` |
| `e2e/loopback_check/loopback_stdout.txt` | 664 | `daa5e9474c8df76d8d49062025456038d227d7f02062d0b1180fadc3ee82606d` |
| `e2e/run1-record/adb_log.jsonl` | 4,857 | `38bb0e44033000cefff4c175763768840e1de7fae1e16f902b18d25001026cab` |
| `e2e/run1-record/desktop.json` | 230 | `37fd5c8f54b7f3fb9bd83313969d5a49e34b0ece75153889c563f702e3e61753` |
| `e2e/run1-record/events.jsonl` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `e2e/run1-record/record.jsonl` | 2,724 | `340be33698c006fd0f3415c98106f28452846346770a29a2d57b610c1aabf0c3` |
| `e2e/run1-record/report.json` | 15,593 | `d12ace4c90cc2aa7de9b539d52914dd00a45e41e8a4fb5d4bce1021e1afc1d1c` |
| `e2e/run1-record/session_stderr.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `e2e/run1-record/session_stdout.txt` | 6,671 | `5f08d7ddbb00cb4b11357fc68fdf866a52e7236363eeb22febf2b5586d76ac41` |
| `e2e/run1-record/session_summary.json` | 6,873 | `bd578f0cbcbc169a6aa98290fa4da62600cd8a72616e4cc4a534bde663322f46` |
| `e2e/run1-record/trace.jsonl` | 653,304 | `f5e5c6e082d9e39428a1577479cb4bd9252c7dfa5b18efa967a714e9e21842c1` |
| `e2e/run1-record/window_stderr.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `e2e/run1-record/window_stdout.txt` | 217 | `6779a1d7f2ff9d98e11f7cb041925298e1962aaa4a44f3e900a948f060ce1cdc` |
| `e2e/run2-win32/adb_log.jsonl` | 4,860 | `e2bc1e3d7f81bbd595ef59f173e5377250c6fb7bf83bffbf31798291a7d7dd06` |
| `e2e/run2-win32/desktop.json` | 230 | `37fd5c8f54b7f3fb9bd83313969d5a49e34b0ece75153889c563f702e3e61753` |
| `e2e/run2-win32/events.jsonl` | 5,969 | `ce478061387b15d2f753a0f10e74d402ce6a4ed7d367324bb92efc10ba7c80f3` |
| `e2e/run2-win32/report.json` | 15,277 | `ceb36bad21cab1ffc1fe3a321253ad16b184ecb795e77ef5af0edd2f4f9ebb9c` |
| `e2e/run2-win32/session_stderr.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `e2e/run2-win32/session_stdout.txt` | 6,260 | `58d95b18b2d76987ee6006548816dcb0932533edfb10373c6cd7499c61f7cbcd` |
| `e2e/run2-win32/session_summary.json` | 6,452 | `81743a8d5ff3278bdef5b3a899bdb67c1b774d1cb2f4cdeaccbfd3174dccead3` |
| `e2e/run2-win32/trace.jsonl` | 658,752 | `ebe3ab3bc00e55eb1dfd568f15d94e84b5ea4e2e5e24f2732888a5336394755b` |
| `e2e/run2-win32/window_stderr.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `e2e/run2-win32/window_stdout.txt` | 217 | `60622871a79aff9707fdcf5aeeeaf952ffe0055cd4288cf976d6a61201b5ab70` |
| `e2e/run3-strict/adb_log.jsonl` | 5,755 | `a4970754b48534f1f6d35186a2801c42e68f83630f3dcd39c838bf99da695212` |
| `e2e/run3-strict/desktop.json` | 230 | `37fd5c8f54b7f3fb9bd83313969d5a49e34b0ece75153889c563f702e3e61753` |
| `e2e/run3-strict/events.jsonl` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `e2e/run3-strict/record.jsonl` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `e2e/run3-strict/report.json` | 16,888 | `ffec9c52b7f8d146a829487e87b8d0121b6bee74c9c28197269242bf840ea8de` |
| `e2e/run3-strict/session_stderr.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `e2e/run3-strict/session_stdout.txt` | 7,308 | `f4613111d0d1a9b3762d054e8be94db918adde2d640f3b421db7b838178506b3` |
| `e2e/run3-strict/session_summary.json` | 7,523 | `2d3cd79456a5dd39c3078dd20b41f2208bb4620b311fe7cefe3f387022bb3458` |
| `e2e/run3-strict/trace.jsonl` | 1,634,904 | `c1530a57c0f1944801cf2850fb8ae51366f7151a0d3e5565148746eecea5334b` |
| `e2e/run3-strict/window_stderr.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `e2e/run3-strict/window_stdout.txt` | 217 | `b70dd8e80e194b3c942b2bed6c2d9ca2d8f26321670e72562304ee56434aea9c` |
| `e2e/run4-toggle/adb_log.jsonl` | 4,859 | `bbe651f7a152c63dd9f04c8fd34e03ba22d408544df8d479dfe1b9a3fea3e2b1` |
| `e2e/run4-toggle/desktop.json` | 230 | `37fd5c8f54b7f3fb9bd83313969d5a49e34b0ece75153889c563f702e3e61753` |
| `e2e/run4-toggle/events.jsonl` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `e2e/run4-toggle/record.jsonl` | 164 | `1360e4ff92d67e4328382f51ded6ee46fa28b485076f157fb2d49b58141ffadf` |
| `e2e/run4-toggle/report.json` | 18,454 | `5c641abb02d2a543781a2de34a28a8e315529c1b6dfaac5ab9c0e33d3288cd2f` |
| `e2e/run4-toggle/session_stderr.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `e2e/run4-toggle/session_stdout.txt` | 8,570 | `ba2f47db24f1a842c3e6568d6b4fcc987e8e106aaf8ba94e1a71731c32b4aedf` |
| `e2e/run4-toggle/session_summary.json` | 8,824 | `ff75e812ececbe4c3a04200b86696f4d8adfbadf0e132ad7f338ee808ad9abd4` |
| `e2e/run4-toggle/trace.jsonl` | 1,383,168 | `c864f2eca7efc947e6b02bf35fc44037460b438f6d8eb4f43e1f3f2d6790b400` |
| `e2e/run4-toggle/window_stderr.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `e2e/run4-toggle/window_stdout.txt` | 217 | `eb996c986f6cbd01beb0535a93939457d5909de8df609a0f97eaa59efe17e4f9` |
| `e2e/run5-disconnect/adb_log.jsonl` | 5,264 | `1e6316a251c3b3393ea7d478c5927b23b8fdd9e041bf6ac85c7b869277e7b8c8` |
| `e2e/run5-disconnect/desktop.json` | 230 | `37fd5c8f54b7f3fb9bd83313969d5a49e34b0ece75153889c563f702e3e61753` |
| `e2e/run5-disconnect/events.jsonl` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `e2e/run5-disconnect/record.jsonl` | 2,841 | `caa6b96303bf5ecee9703072e35b8c94ce1a535d7935fea9394baa587aac1f56` |
| `e2e/run5-disconnect/report.json` | 16,968 | `055b03cdfbb87bd1e2fff1c5cb2788507935fd1bad46be2f72759de933cce5d6` |
| `e2e/run5-disconnect/session_stderr.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `e2e/run5-disconnect/session_stdout.txt` | 6,916 | `4fbad41b266532cd25960dc3333f74e2d117de5382ee02f2141da3818090e1ee` |
| `e2e/run5-disconnect/session_summary.json` | 7,131 | `9753ec6a3f60e2c3d6a0239d9dc63ac43b8f083d79b46d31167910fb19515a86` |
| `e2e/run5-disconnect/trace.jsonl` | 1,122,339 | `fe341b4f0f8c3c42ee8c3fd08178f2375d92d6b9ba6ff38e22ce35c0a8bf3f7b` |
| `e2e/run5-disconnect/window_stderr.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `e2e/run5-disconnect/window_stdout.txt` | 217 | `caeb2b86a5d366691beba9280a5023765a58b71ad735236da3b5b2fc78cc5a33` |
| `evidence-stats.json` | 28,859 | `75a39bccf797f197ed12eb4d525b35e6f4db2919064dbc1ea838975342f5db2a` |
| `gates/clippy.log` | 822 | `be9e75d450e205eed5c830d0d12682102d438e76fc8ac9ad96669e50da1488ee` |
| `gates/exe.txt` | 234 | `e81c27fc2884472d6f05defcde1dae84c6f725a5d4a4ca8e8200ba5711db6e9e` |
| `gates/fmt.log` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `gates/git_diff.patch` | 128,254 | `6080790c0d13db721de8262f4c73cd2ab00e48484d2b13bff411ac077d87ae6a` |
| `gates/git_diff_deps.txt` | 1,498 | `9ac1ddd9e24b14ed154b1a80e99e03426e2141c4f74571adf7957191930d8704` |
| `gates/git_diff_names.txt` | 610 | `78be31859432af41669a705d96d96be9c6da5bf745966ebb8cfc6943ecde1cde` |
| `gates/git_diff_stat.txt` | 1,244 | `580367f7222dab9f9bbb98a1b13284755b9132b91c6a639b5399f755015c60ce` |
| `gates/git_head.txt` | 86 | `0ecea9c9ba9bb8000e91c79fbca100fdb0d7fe938c7f06721b176f04edec234b` |
| `gates/git_status_branch.txt` | 1,198 | `a182fdb457316e1186a023838f8bbe2246a9c669fb129b1b8ed5cbce3c529b4b` |
| `gates/git_untracked.txt` | 470 | `b4645bed9d8dfc4b6e4bb215d711c93ca2fe76bc1077dc209d3dcfe7c07e3bd7` |
| `gates/py_e2e_loopback.log` | 2,434 | `b55d9fc45b887f36c3b4dbe0b4c05adae2275094bf2b2d5c2969919a1521d995` |
| `gates/py_old_reference.log` | 6,036 | `6117a4c70c0ba1a2f4d74753c47d010b0080ce000f8e40df2cb4612c07103eea` |
| `gates/py_test_touch_stage6.log` | 1,900 | `b871c96a3d3ddc3fb75c418f39c3ccbb19593e6a6dbc52366978bafc77c4b3ca` |
| `gates/run_gates.ps1` | 2,884 | `1b23c94c750f3c79d65f37ae1e04da499303e8ed5272807cf3dd23fca991554e` |
| `gates/source_inventory.txt` | 1,199 | `de8f877eec77aae01f22148cd1af1c9cbc1a541142eadd095b8fb3d08e374458` |
| `gates/summary.txt` | 205 | `eb67add4755e3e37eb1be0719b9e1377df44a0141036c9acfddbe0dea2601448` |
| `gates/test.log` | 168,816 | `dda50708847a9f69e6e2df83c6d6568f4cf7e23e93230372bf575a401b54be50` |
| `gates/test_summary_lines.txt` | 7,618 | `7256d63464d8c859d85c4b82f1a6b85c5f820eaea324f1f35847731577144ff5` |
| `gates/xtask.log` | 175,558 | `b2e1b22b87ad095c1448586e64e59af13e7dc3dd45e0b5b729158e33dd65c2a7` |
| `probes/inspect_summary.py` | 1,064 | `dce07f095558ae72c4e0a159f2162a22fd801d65e6a353cc3eb0bd7feed07894` |
| `probes/out/input_help.txt` | 2,958 | `54a9af0de5f6d06117815fa9e880123042f651150386216720bebc5101fcdb27` |
| `probes/out/input_probe_results.json` | 36,065 | `fc33f980b222014afb033b98752725a8e8949bde8e35a6f4686e648a8681c34f` |
| `probes/out/inspect_summary.txt` | 2,939 | `b9c1ed32fe33d3ceda2f1fea035810f0c51577c6bd0e3ace54ed2c33126f79b5` |
| `probes/out/probe_input_final.log` | 12,542 | `9aa440e308338b61f07526e5b1dc2f67d507e79ebdf73622ad7b9c9aaba2c100` |
| `probes/out/s10_record.jsonl` | 281 | `9722138d55186d29fddbedaa362001085b202d632f8d2be32108991eca4d63bf` |
| `probes/out/s10_takeover.stderr.txt` | 207 | `0c9d758596029b7971344e44b5025ac294bd75babc9c316261052698fe0a8590` |
| `probes/out/s10_takeover.stdout.txt` | 527 | `8ab7aff72ae346841fc41f436a4a3822d7b55a872073dab2832a4f369b2e62a4` |
| `probes/out/s11_record.jsonl` | 117 | `088c35340e7f8367f916ccf04b887bfd6be0ca1274feacb7c83c607967f8cc51` |
| `probes/out/s11_watchdog.stderr.txt` | 156 | `50480d7581fe380ae56a1ddd2442964dc58f874bb12cde8571a208f1c56083b8` |
| `probes/out/s11_watchdog.stdout.txt` | 527 | `6a101904ba7d43f38b9c12a6203b94507049f6e4023ee5a9833295b4f48a24d3` |
| `probes/out/s12_record.jsonl` | 117 | `30f07065736bb68460652d26c1c6835e577881e911f7fef17b6d80f13796628a` |
| `probes/out/s12_stop_held.stderr.txt` | 150 | `2748645ec25f776480266f16b97ca87c5f4767d639c25e1ab79563bb3f1ad2da` |
| `probes/out/s12_stop_held.stdout.txt` | 526 | `9afc629bb53e9790d9025a4db024999fe9545cc49bccfb88e7ca6a115040dcb5` |
| `probes/out/s13_record.jsonl` | 292 | `92d4f8865653f6e8d0a3bd7555cbc2e6019893c6901636eee8714cd5b861ee55` |
| `probes/out/s13_scroll_click.stderr.txt` | 97 | `d3e047ac48b88e2269f1c53873b9f4b06495c3f36ca3ce1cce2c2ed54acb931a` |
| `probes/out/s13_scroll_click.stdout.txt` | 527 | `bb0b0b8d91e7f530b9df8f8b2b00aacc385f1b831ead903b79e221eb75321f10` |
| `probes/out/s1_basic.stderr.txt` | 97 | `926ece524efbfe9bb63af9be1c661f2c72b56450cb899989d931a7ac89942ee6` |
| `probes/out/s1_basic.stdout.txt` | 527 | `9922def3fecf5c2d366beee462cb504de949a5d3812288c65a17358d4bb036c4` |
| `probes/out/s1_record.jsonl` | 211 | `a59f68c1a7161457de08d979db6b56c359f7c38f28116e333f42b073d2fbf80c` |
| `probes/out/s1b_null.stderr.txt` | 97 | `27b653cf67cd824e80444348a4aac1889fafde67950e9894432c22c73b5cd522` |
| `probes/out/s1b_null.stdout.txt` | 71 | `9358be374d60b95c3694cb26cf1a19eddb0143301f941f06d3a06fb7a39003b1` |
| `probes/out/s2_notices.stderr.txt` | 284 | `bdd00334dc38cda6b4ce5412341925bf7a336af70e51f13e5e437d55b3dca6e9` |
| `probes/out/s2_notices.stdout.txt` | 1,034 | `47d180b351a14e32f2c354bb39d3445307179897ab6baa660fffba4b5ef07d49` |
| `probes/out/s2_record.jsonl` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `probes/out/s3_double.stderr.txt` | 97 | `92572a7ea053452986421a686f8b652f9c161a55ee59ea131c8dd84bcd1703f5` |
| `probes/out/s3_double.stdout.txt` | 527 | `3de7f08aa2f20ebf772b0fb0886913faee528240d8dbc52059a67fec2b307270` |
| `probes/out/s3_record.jsonl` | 328 | `9d4ddd3a05b5d63201f40e9be200fe5f03b9fc8b540623a17728ba33f036dc0b` |
| `probes/out/s4_record.jsonl` | 328 | `2bb2c3c7f88ef8f34b4c7c788e6a1ef7cffba0bdd3fa86d163c82b4c4228db9e` |
| `probes/out/s4_strict_ok.stderr.txt` | 160 | `298b4a07eadd3885ba637a05781d352aac9f81f8f25a363d749b85d72e956ac8` |
| `probes/out/s4_strict_ok.stdout.txt` | 533 | `8fd56025a9d7584a83905afa0e29c254b2708e350449fa6c57dce6073839f226` |
| `probes/out/s5_bad_proof.stderr.txt` | 134 | `e43383c90b9df57b6eb35f8e4dd57d408f113c573bdb4d7400145ca0a1e4f7c8` |
| `probes/out/s5_bad_proof.stdout.txt` | 531 | `d19423336acdc3e6803766e8b5d043a8ec0ebeb83697a7c9c2419faf2726d2d9` |
| `probes/out/s6_strict_legacy.stderr.txt` | 234 | `d888033d92b8f2b1720a8d845fc9cea7240f57ff44ae09a45fa203ea6d6e45f7` |
| `probes/out/s6_strict_legacy.stdout.txt` | 531 | `9da4e9f3cfb2f5a753e92f0e26b891a8f3d2cabd896b8c42658df5a750022dc6` |
| `probes/out/s7_rate_limit.stderr.txt` | 594 | `ff2e4bb422fd872e5cd208d3c108c2f9a81fa44e8e5110967915f0d5aeae7251` |
| `probes/out/s7_rate_limit.stdout.txt` | 531 | `f3e9b3ecf8135b1580b920382fb86c68bfac5d6f871199a00d73260368f00d16` |
| `probes/out/s8_recovery.stderr.txt` | 557 | `1d2f9f7acbdd786fb73665f5773a9ebb14dbebefa2b4ec31f26c1b346e253dfc` |
| `probes/out/s8_recovery.stdout.txt` | 531 | `8911b6cc4bce2301f81c727c35d7dc3cd53fca469a3816a1a7838f7434a7ecbe` |
| `probes/out/s9_compat.stderr.txt` | 311 | `7823101a478a7af770ca57e34eea9eda517d30fbc5939a27f14dcc2b4b4d29f7` |
| `probes/out/s9_compat.stdout.txt` | 533 | `d4b313a70029f853f0019cdf2244a3322451a2064c23fa41c43ff2680c7c065d` |
| `probes/out/s9_record.jsonl` | 492 | `81dfeccce8e640a406b7b8465cc6e4021e33b7ebaa766524cf9854655c11b3db` |
| `probes/out/sess_help.txt` | 5,449 | `a90b9206ac636395e4e77dbc916d179c161146da68074ccde4d75620da4a1c32` |
| `probes/out/sess_s1_off.stderr.txt` | 149 | `0befeafc542b968ea9e5484f97aab68f243d05d5a3f2737104841ca0f365c7c9` |
| `probes/out/sess_s1_off.stdout.txt` | 2,631 | `3bd0fb7883c829db90d53fe1b13919a555b5637d5d6309ec0c88fc0142b7b783` |
| `probes/out/sess_s2_on.stderr.txt` | 426 | `a5c3a88564ffb084bb65f8abdffc2a5a9f6e1a1415c49d9a4594a099908f9f47` |
| `probes/out/sess_s2_on.stdout.txt` | 2,981 | `1a2f7bf5d88f1e555a3e50c2ecbdfe0c80a77609da6f1b3d5e3c674ad4826cfe` |
| `probes/out/sess_s2_record.jsonl` | 164 | `d8c08b4ddd141e9b51f44e1e456cb9a10ce06a387005733fbcefcfae474daed9` |
| `probes/out/sess_s3_record.jsonl` | 117 | `abdd6758caafb0a0f30372df59ac9cd6ed8acf914bb98fd49177a959152f6d34` |
| `probes/out/sess_s3_toggle_off.stderr.txt` | 642 | `c112e7a46908777b2805cfaa8b1a1fb22c850647bd89fd752a16b8a556f15a45` |
| `probes/out/sess_s3_toggle_off.stdout.txt` | 3,336 | `90e78c3ecba881d8c50fd1056f3f53e505b15a43f6bc50fb8e3408e0a96ec8fc` |
| `probes/out/sess_s4_record.jsonl` | 164 | `426e7897145d7563a214211b4a67e667135aadbe62408f1f2c774fbf0f92615f` |
| `probes/out/sess_s4_toggle_on.stderr.txt` | 476 | `a19d78ffd5c2a10416bc30c1ec74853feebede623b0ea671d5d97e44af6945b4` |
| `probes/out/sess_s4_toggle_on.stdout.txt` | 3,157 | `618222e50776050b976c47f5578584c526b8a6ebc8db1e87ccdac42d97d0f145` |
| `probes/out/sess_s5_record.jsonl` | 164 | `26a9894d943bb0269ba8e8167403e669ea256ef803d34ec274e41a99d7422d7e` |
| `probes/out/sess_s5_strict.stderr.txt` | 574 | `c9b063f776f5f89149b47704fbf415379209d249b5b849a2e6947b12b4341e32` |
| `probes/out/sess_s5_strict.stdout.txt` | 3,154 | `9c0c14d8f9265fa132b95fbb42a0b8bfc2a0a4b7447895e5fe35b8bfdd78d298` |
| `probes/out/sess_s6_bind.stderr.txt` | 338 | `a5c0c6121cbdd0bb9667fbe7173eb56a9a18a8b271f5b81dff5bf6380dd71fea` |
| `probes/out/sess_s6_bind.stdout.txt` | 2,824 | `369bec9d68ffdbe96d8c2a71a1d7ac556dfd5686d4f1503e53441db1fbf331de` |
| `probes/out/sess_s6_record.jsonl` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `probes/out/session_probe.log` | 3,441 | `c7a1336dee6b2e98b33c531709eddeaec13a64aae62895b3a9ae43246cecf34f` |
| `probes/out/session_probe_final.log` | 6,866 | `6d6a1597e4cfaea7e72c10e4b27ce73ae230f7f741de7a84f2705adf9b8421c4` |
| `probes/out/session_probe_results.json` | 28,828 | `473d52f122a2831288619d69a7adf1cba5fcf1785ad97ba2d84e52bada169da7` |
| `probes/probe_input.log` | 12,318 | `ed5bb5af1a1dd690dd55d4e79bf3ef1b319f87ad4df50738b0bfc2eed6f21a23` |
| `probes/probe_input.py` | 44,166 | `52c97abbdae212745bf5298a2e204b3b147ec2d284272c08e75406e8467eeea4` |
| `probes/probe_session.py` | 21,428 | `71675056195900002ffaebda99943e665a79d256cba89383ae1a7b6b2c24ffa7` |
| `probes/replay_stage3.bin` | 29 | `7c63dcbbcd1cf3b8c92e7fd39ad9a702c8fc66c0850f51ea67366c678e0c2ad9` |
| `release/auto-release-3.0.0-beta.7.json` | 1,315 | `0a04d400a46e1c7ebb5123695fbb5e257b34e4eef83716af76a061ed9b2f8157` |
| `release/build-facts.json` | 1,153 | `9264470d4fb4375a8af6e8b4059d73da6c6a0d530909e37a53e4be3ef21ecedc` |
| `release/github-actions-rust-ci-a45d1f1.json` | 1,864 | `2e5d386f8dcc602d8fc376ae6fb7156b43d10782a64fb4ecc1f003c9d6beb7cd` |
| `release/github-actions-rust-ci-ed2ea3f.json` | 1,864 | `7688dc02b86e1b6e8fe3d45f90abaa9e0c51bfbdb720b85ca9837824608b6fdd` |
| `release/post-release-verification.md` | 27,043 | `c5a166daeb739fcb180269c8b2c314dcb6d7f18e9b9f1917753da4149d2365b6` |
| `verifier-report.md` | 62,641 | `e1d92d40f764616589cb80406dc9932a9e0e970ab2fda7b57b81ff0610d45e5c` |
