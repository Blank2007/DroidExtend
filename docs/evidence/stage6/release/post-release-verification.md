# 阶段 6 发布后核对（3.0.0-beta.7）

> Post-Release Verification — DroidExtend 3.0.0-beta.7 (Stage 6)

- **核对人**：stage6-verifier（独立于发布执行者；只读核对，未运行 `auto_release`，未修改发布资产、tag、release、实现代码或既有文档）
- **核对时间**：2026-12-19 03:47–04:20 +08（Asia/Shanghai；未特别标注的时间均为 +08，UTC 以 Z 标注）
- **仓库 / 分支**：<https://github.com/Blank2007/DroidExtend> · `rust-rewrite`
- **发布页**：<https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.7>
- **原始记录**：`tools/tmp/stage6-verify/release_post/`（API 快照、下载副本、CI 日志、diff、哈希清单与一致性脚本输出）
- **不改动项核对**：`docs/evidence/stage6/verifier-report.md` 未修改，仍为 62,641 B / SHA256 `E1D92D40F764616589CB80406DC9932A9E0E970AB2FDA7B57B81FF0610D45E5C`，与发布 zip 内副本一致。

## 1. 结论

****PASS（通过；含 fix-forward 处置，无未解决 BLOCKER/MAJOR）****

发布页、tag `v3.0.0-beta.7`、6 个资产与元数据核对全部通过。发布 commit `ed2ea3f` 的 Rust CI run `50375507171` 为 failure（MAJOR-1：test-only 测试夹具依赖真实虚拟桌面），按 fix-forward 处理：收尾提交 A（`a45d1f1`）仅含两处 test-only 修复与文档/证据回填，其 Rust CI run `50379988809` 结论 **success**（fmt / clippy / 全量 1174 tests / binary smoke / xtask 全通过，其中包含此前失败的测试与竞争测试）。已发布 tag、release 与 6 个资产保持指向 `ed2ea3f` 且逐字节未变。

| # | 核对项 | 结果 | 关键证据 |
|---|---|---|---|
| 1 | 发布 commit 存在、父提交与分支正确 | PASS | `ed2ea3f314dbbb98aafdecfbf13263257826ce6e`，parent `16943ffea2a7da98182475d05e0c19c2ff7839c6`，发布时 `rust-rewrite` = `ed2ea3f…`（`verify_release_result.json`、`post_head.txt`） |
| 2 | tag `v3.0.0-beta.7` 指向发布 commit | PASS | 本地 annotated tag `923da5b2…` 与远端 annotated tag `af30efa0…` 均 peel 到 `ed2ea3f…`（见 OBS-P1） |
| 3 | GitHub Release 为 prerelease、draft=false、tag/名称正确 | PASS | release id `488400620`，`tag_name=v3.0.0-beta.7`，`name=DroidExtend 3.0.0-beta.7`，`prerelease=true`，`draft=false` |
| 4 | 正文前三行为三行 beta 警告 | PASS | 前 3 行逐字为 `⚠️极度不建议更新该beta版`；第 4 行为 `# 3.0.0-beta.7 —— 阶段 6 输入与触摸移植（预发布）` |
| 5 | 6 个资产大小 / SHA-256 与远端一致 | PASS | 本地文件、Release API `size`+`digest`、独立下载字节三方一致（§3） |
| 6 | GitHub `latest` 仍指向 v2.4.9 | PASS | `/releases/latest` → `v2.4.9`，`prerelease=false` |
| 7 | 发布前 test-only 修复（`SUMMARY_KEYS` 缺 `touch`） | PASS | 仅 `tests/test_rust_session_interop.py`；独立复跑 22 tests OK（§4） |
| 8 | 发布 commit `ed2ea3f` 的 Rust CI | **FAIL（MAJOR-1）** | run `50375507171`：`dx-input` lib 测试 `null_injector_logs_release_and_recording_injector_records` 失败（§5.1），产品代码无缺陷 |
| 9 | 收尾提交 A：仅 test-only 修复 + 文档/证据 | PASS（仅 test-only + 文档/证据） | `a45d1f1027b0a6f874c70d1f049ccb3c6402ca62`，parent `ed2ea3f`，10 文件（+174/-40）：`rust/**` 仅 `dx-input/src/injector.rs` 测试 +4 行与 `dx-session/tests/stage3_contract.rs` 测试 1 行；其余 8 个为文档/证据；产品源码 0 改动（§5.2） |
| 10 | 收尾提交 A 的 Rust CI | **PASS**（run `50379988809` conclusion=success） | job `155429725376` 全部 steps success；63 条 `test result` 全 ok，合计 2,348 passed / 0 failed / 0 ignored（cargo test 1174 + xtask check 1174）；xtask `Result: PASS - 36 suites; 1174 passed; 0 failed; 0 ignored`；此前失败测试与竞争测试均 ok（§5.2） |
| 11 | 发布 commit 与预提交快照/冻结源码一致 | PASS | 预提交 12,582 文件 0 变化/0 缺失；HEAD 868 文件与预提交 blob 0 不一致；产品源码相对 beta.6 冻结快照仅版本字符串（§6） |
| 12 | 当前工作树与发布提交/收尾提交一致 | PASS（截至 commit A） | HEAD=`a45d1f1…` = 远端 `rust-rewrite`；`git diff HEAD` 为空；工作树仅 `?? docs/evidence/stage6/release/github-actions-rust-ci-a45d1f1.json`（CI A 归档，待/随提交 B 入库） |
| 13 | `verifier-report.md` 与发布 zip 未被改动 | PASS | 62,641 B / `E1D92D40…`；zip 326 条目 `testzip=None`，内含 `evidence/stage6/verifier-report.md` 同哈希 |

## 2. 发布元数据

- **Release**：id `488400620`；`tag_name=v3.0.0-beta.7`；`name=DroidExtend 3.0.0-beta.7`；`draft=false`；`prerelease=true`；`target_commitish=ed2ea3f314dbbb98aafdecfbf13263257826ce6e`；`created_at=2026-12-18T19:50:02Z`；`published_at=2026-12-18T19:50:07Z`；URL <https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.7>。
- **发布 commit**：`ed2ea3f314dbbb98aafdecfbf13263257826ce6e`（简称 `ed2ea3f`），parent `16943ffea2a7da98182475d05e0c19c2ff7839c6`，分支 `rust-rewrite`；作者/提交者 `Void_Blank <158999205+Blank2007@users.noreply.github.com>`；日期 2026-12-19 03:49:55 +08；标题 `3.0.0-beta.7 —— 阶段 6 输入与触摸移植（预发布）`；共 197 个文件（161 个 `docs/evidence/stage6/**` 证据归档 + 36 个非证据文件）。
- **Tag**：本地 annotated tag `v3.0.0-beta.7` object `923da5b245482fea68336721ce18b9f85af45b6b`（tagger `Void_Blank`，tagger date 1797623395 +0800，message `DroidExtend 3.0.0-beta.7`）→ peel `ed2ea3f…`；远端 ref `refs/tags/v3.0.0-beta.7` object `af30efa053212f7ea20e2519cbd6798918a8ffc4`（annotated tag，message `DroidExtend 3.0.0-beta.7`，tagger 2026-12-18T19:50:02Z）→ peel `ed2ea3f…`。两者 object 哈希不同但指向同一 commit（见 OBS-P1）。
- **分支**：验证时 `rust-rewrite` 远端 = `ed2ea3f…`（`git ls-remote` 与 GitHub API 一致）；收尾提交后见 §5.2。
- **auto_release 记录**：`tools/tmp/stage6-release/auto-release-run2.log` 显示 `done/verified (6 assets, warning lines=3, latest=v2.4.9)`（该日志由发布执行者生成，verifier 只作为参考，所有关键结论均由独立 API/下载/git 核对复验）。

## 3. 资产核对（本地、Release API、独立下载三方一致）

| 资产 | 大小 (B) | SHA-256 | 核对 |
|---|---:|---|---|
| `DroidExtend-Setup-3.0.0-beta.7.exe` | 41,529,373 | `FB501D9508A47559061C97A7C35F72FC907B3B018671FC62ECD1B704CB27A80D` | 本地=API `size`/`digest`=下载字节；`state=uploaded` |
| `DroidExtend.apk` | 153,891 | `7152853C80D400D5C81C8014CEC7D14222CF449682CF36EFE8EE935F5C823074` | 同上；APK versionCode 72 / versionName `3.0.0-beta.7`（发布前 §12 已核） |
| `dx-app-3.0.0-beta.7.exe` | 3,251,712 | `E2AD969F2467649C3F11E8DF44A94F4CD102B2B81EB69F42263404CD3097D6E3` | 同上；`--version` = `DroidExtend 3.0.0-beta.7 (stage 6: input-touch)` |
| `Stage6-AcceptanceReport-zh.md` | 44,891 | `8FADF439625C04F5217019F16D5EEB13A92BF6027AC0680A078CD7ED29A2AEA8` | 同上；与发布前一致 |
| `Stage6-AcceptanceReport-en.md` | 47,543 | `30DCE366B0A6F51C55B5AF18645299838BB61C572223BA24DE2995FA1D72EFED` | 同上；与发布前一致 |
| `Stage6-Evidence-and-Rust-Input.zip` | 3,691,230 | `548AB83822BFBA7BFDCF95597BB589FC6B2FB7E1EB4F340247AD6811027F8FED` | 同上；326 条目，`testzip=None`；含 `evidence/stage6/verifier-report.md` 62,641 B / `E1D92D40…` |

- 独立下载副本保存在 `tools/tmp/stage6-verify/release_post/downloads/`，逐字节哈希见 `verify_release_result.json`。
- 发布正文中的 6 条资产校验行与上述 SHA-256 一致（`verify_release.py` 已核对）。

## 4. 发布前 test-only 修复（`tests/test_rust_session_interop.py`）

- **原因**：首次 `auto_release` 的 Python 全量套件 8 项失败，根因是阶段 6 `session run --json` 摘要新增 `touch` 对象，而 `tests/test_rust_session_interop.py` 的 `SUMMARY_KEYS` 未包含 `touch`（`assert_summary_shape` 失败）。
- **改动（仅测试文件）**：`SUMMARY_KEYS` 增加 `"touch"`；新增 `TOUCH_KEYS`（14 键：`enabled, active, port, auth, active_client, events, clients, notices, received, merged, double_clicks, rejected_auth, legacy_clients, authenticated_clients`）；`assert_summary_shape` 断言 `touch` 键集合与 `enabled=False`、`active=False`、`port=0`、`auth="compat"`。diff 见 `release_post/test_rust_session_interop.diff` 与 `release_commit_testfix.diff`。
- **独立复跑**：`python -m unittest tests.test_rust_session_interop` → `Ran 22 tests in 18.395s` / `OK`（`release_post/test_rust_session_interop_rerun.log`）。
- **未改动项**：发布前 `verifier-report.md`、两份验收报告与 zip 内其他内容哈希均与阶段 6 冻结时一致；zip 因包含该测试文件而重建（大小 3,691,230 B / `548AB838…`）。
- **限制**：Python 全量套件（345 tests OK，110.174s）由发布执行者在 `auto-release-run2.log` 中运行，verifier 未完整重跑；verifier 独立运行了 `test_rust_session_interop`（22 OK）以及阶段 6 相关的 `tests/test_touch_stage6.py`、`old_reference.py`、`e2e_touch.py --loopback-only`（见主报告 §12）。

## 5. Rust CI 核对

### 5.1 发布 commit `ed2ea3f`：Rust CI 失败（MAJOR-1）

- **Run**：id `50375507171`，workflow `Rust CI`（`.github/workflows/rust.yml`），event `push`，`head_sha=ed2ea3f314dbbb98aafdecfbf13263257826ce6e`，`head_branch=rust-rewrite`，`run_attempt=1`，`status=completed`，`conclusion=failure`，created `2026-12-18T19:50:02Z`，updated `2026-12-18T19:51:14Z`；URL <https://github.com/Blank2007/DroidExtend/actions/runs/50375507171>。
- **Job**：`Rust baseline (fmt, clippy, test, xtask)`，id `155413265538`，started `19:50:06Z`，completed `19:51:14Z`；URL <https://github.com/Blank2007/DroidExtend/actions/runs/50375507171/job/155413265538>。
- **Steps**：Set up job ✅；`actions/checkout@v4` ✅；Install pinned Rust toolchain (MSVC) with rustfmt and clippy ✅；Check formatting ✅；Lint (clippy, warnings are errors) ✅；**Build and run tests（`cargo test --workspace --all-targets`）❌ failure**；Minimal dx-app binary smoke ⏭ skipped；xtask version and check ⏭ skipped；Post checkout ✅；Complete job ✅。
- **失败测试**（`release_post/ci_job_155413265538.log`）：
  - `test injector::tests::null_injector_logs_release_and_recording_injector_records ... FAILED`（L1164）。
  - `panicked at dx-input\src\injector.rs:1036:9: assertion left == right failed: left: 34936, right: 65535`（L1180-1185）。
  - `dx-input` lib：`test result: FAILED. 34 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`；随后 `error: test failed, to rerun pass -p dx-input --lib`、`Process completed with exit code 1`。
  - 失败前已通过的 suite：dx-app lib 107 / main 0 / stage3_cli 9 / stage4_cli 10 / stage5_gap03_cli 15；dx-core 132 + 48；dx-device 252 + 74；dx-display 66（均 `ok`、0 failed）；`dx-input` 之后的 crate 未在本次 run 中执行。
- **根因**（代码级，见 `release_post/ci_root_cause_calc.txt`）：
  - 该测试位于 `rust/dx-input/src/injector.rs:1011-1042`（发布 commit 行号），调用 `recording_injector(log, 500, Some(desktop))`，其中 `desktop = rect_of(0, 0, 1920, 1080)` 只设置 `desktop_override`，未设置 `rect`。
  - `CoreInjector::new`（`rust/dx-input/src/injector.rs:147`）：`let desk = desktop_override.unwrap_or_else(win32::physical_desktop);`；`CoreInjector::map`（`rust/dx-input/src/injector.rs:206-212`）：`let rect = self.rect.unwrap_or_else(win32::virtual_desktop);` → 映射源矩形取自**运行机器的真实虚拟桌面**。
  - GitHub Windows runner 虚拟桌面 1024×768：`screen_x = 1023`，`abs_x = round(1023 * 65535 / (1920-1)) = 34936`，与 CI 日志的 `left: 34936` 完全吻合；而断言期望 `touch_to_abs(rect 1920×1080, desk 1920×1080, 65535, 65535) = 65535`。
  - 本机虚拟桌面 2560×1600：`screen_x = 2559`，`raw = 87391` 被 clamp 到 65535，恰好与期望相等，因此本地与此前 `gates` 全绿（`release_post/local_failing_test_rerun.log`：本机单测复跑 1 passed）。
  - **性质**：test-only 环境依赖缺陷；产品运行时的触摸映射逻辑正确，发布资产 `dx-app-3.0.0-beta.7.exe` 行为不受影响。
- **处置**：lead 决策 **fix-forward**，不移动 tag、不修改已发布 release 资产；通过收尾提交 A 修复测试夹具（见 §5.2）。

### 5.2 收尾提交 A（fix-forward）— Rust CI 通过

- **Commit**：`a45d1f1027b0a6f874c70d1f049ccb3c6402ca62`（简称 `a45d1f1`），parent `ed2ea3f314dbbb98aafdecfbf13263257826ce6e`，作者/提交者 `Void_Blank`，日期 2026-12-19 04:16:36 +08（UTC 2026-12-18T20:16:36Z），标题 `阶段6收尾：fix-forward 修复 test-only 环境依赖与断言竞争，回填 beta.7 发布事实与归档`。已推送至 `rust-rewrite`（远端 = `a45d1f1…`；`git ls-remote` 与 API 一致）。
- **Diff 范围**（`git diff --name-status ed2ea3f..a45d1f1`；`commit_a_show_stat.txt`、`commit_a_rust_diff.patch`、`commit_a_docs_evidence_diff.patch`）：10 文件，+174/-40。
  - `rust/dx-input/src/injector.rs`（+4/-0，全部位于 `mod tests`，hunk `@@ -1026,6 +1026,10 @@`）：3 行注释 + `recording.set_rect(Some(desktop));`，将测试映射矩形固定为 `desktop`（1920×1080），消除对运行机器真实虚拟桌面的依赖。**无产品代码改动**。
  - `rust/dx-session/tests/stage3_contract.rs`（+1/-1，测试函数 `server_new_connection_replaces_old_and_resets_phone_state`）：把 `fx.connected.lock().unwrap().len() == 2` 并入 `wait_until` 条件（等价于原文下一行断言前移进等待循环），避免第二路 `on_connected` 回调尚未完成时提前断言导致失败及 `MutexGuard` 中毒。**无产品代码改动**。
  - 其余 8 个文件：`CHANGELOG.en.md`（+2/-1）、`docs/ADR.en.md`（+1/-1）、`docs/ADR.md`（+1/-1）、`docs/STAGE6_INPUT_AND_TOUCH.en.md`（+25/-18）、`docs/阶段6-输入与触摸.md`（+26/-17）、`开发日志.md`（+2/-1），以及新增 `docs/evidence/stage6/release/auto-release-3.0.0-beta.7.json`（42 行）与 `github-actions-rust-ci-ed2ea3f.json`（70 行，release 证据与 `ed2ea3f` CI 失败归档）。`rust/**` 除上述两个测试文件外无其他文件变化。
- **CI（commit A）**：run `50379988809`，workflow `Rust CI`（`.github/workflows/rust.yml`），event `push`，`head_sha=a45d1f1027b0a6f874c70d1f049ccb3c6402ca62`，`head_branch=rust-rewrite`，`run_attempt=1`，created `2026-12-18T20:17:00Z`，updated `20:19:07Z`，`status=completed`，`conclusion=success`；URL <https://github.com/Blank2007/DroidExtend/actions/runs/50379988809>。
  - Job `Rust baseline (fmt, clippy, test, xtask)` id `155429725376`（started `20:17:05Z`，completed `20:19:07Z`，URL <https://github.com/Blank2007/DroidExtend/actions/runs/50379988809/job/155429725376>）：10 个 steps 全部 `success`（Set up job、checkout、Install pinned toolchain、Check formatting、Lint clippy、**Build and run tests**、**Minimal dx-app binary smoke**、**xtask version and check**、Post checkout、Complete job）。
  - 日志（`release_post/ci_job_155429725376.log`，3,254 行）：63 条 `test result:` 全部 `ok`，合计 **2,348 passed / 0 failed / 0 ignored**（`cargo test --workspace --all-targets` 与 xtask check 各自 1,174 条，36 suites × 2）；`xtask` 末尾 `2026-12-18T20:19:03.6982739Z Result: PASS - 36 suites; 1174 passed; 0 failed; 0 ignored`；此前失败的 `test injector::tests::null_injector_logs_release_and_recording_injector_records ... ok`（20:18:25Z 与 20:19:03Z 两次运行均通过）；`test server_new_connection_replaces_old_and_resets_phone_state ... ok`（20:18:34Z 与 20:19:03Z）。
  - Tag / release 未变：`verify_commit_a_result.json` 复核 tag `v3.0.0-beta.7` 仍 peel 到 `ed2ea3f…`、release `target_commitish=ed2ea3f…`、6 个资产 size/digest/state 与 §3 完全一致。

## 6. 一致性与防篡改核对

- **预提交快照**：03:49:12 采集工作树全部非 `.git/target/tmp/dist/__pycache__` 文件 SHA-256（12,582 个，`release_post/pre_commit_hashes.txt`）、`pre_commit_diff_stat.txt`（发布 commit 前工作树 26 文件 +1228/-62）、`pre_commit_diff.patch`。
- **发布后工作树 vs 预提交快照**（`check_post_consistency.py` → `post_consistency_result.json`）：`PRECOMMIT_FILES=12582`、`CHANGED_NOW=0`、`MISSING_NOW=0`；`HEAD_FILES=868`、`HEAD_TREE_VS_PRECOMMIT_BLOB_MISMATCH=0`、`HEAD_FILES_NOT_IN_PRECOMMIT=0`。即发布提交 `ed2ea3f` 的 868 个 tracked 文件与预提交快照逐字节一致，发布后工作树未出现额外未审改动。
- **发布 commit 相对 beta.6 冻结源码快照**（`beta6_frozen/`，194 文件）：非证据文件中 19 个同字节（含 `dx-input/src/{auth,injector,lib,server,types,win32}.rs`、`dx-input/tests/loopback.rs`、`dx-app/src/cli/{input,session}.rs`、`dx-app/src/cli.rs`、`dx-session/src/session.rs`、`dx-session/tests/{session_behavior,stage3_contract}.rs`、`dx-core/src/lib.rs`、`dx-app/Cargo.toml`、`tests/test_touch_stage6.py`、`README*`）；4 个仅版本归一一致（`rust/Cargo.lock`、`rust/Cargo.toml`、`rust/dx-core/tests/stage1_contract.rs`、`tools/installer/DroidExtend.iss`）；9 个其他差异（`non_evidence_diffs_vs_beta6_snapshot.txt`）：
  - 文档：`CHANGELOG.en.md`（回填 170 文件、7,290,159 B 证据索引统计）、`开发日志.md`；
  - 版本/版本码：`android/AndroidManifest.xml`（versionCode 71→72、versionName beta.7）、`host/version.py`（beta.7、APP_DATE 2026-12-19）、`rust/dx-core/src/version.rs`（测试 `3.0.0-beta.7` 与 `pre == "beta.7"`）、`rust/dx-device/src/apk/tests.rs`（`Some(72)` + beta.7）、`rust/dx-device/tests/stage2_contract.rs`（`Some(72)` + beta.7）、`tests/test_rust_device_interop.py`（`(72, "3.0.0-beta.7")`）；
  - test-only：`tests/test_rust_settings_interop.py` fallback 由 `("3.0.0-beta.6", 5, "media-capture")` 改为 `("3.0.0-beta.7", 6, "input-touch")`（已记 OBS-B1）。
  - 其余 675 个为 `beta6_frozen` 快照未收录的仓库既有文件；**发布 commit 中阶段 6 运行时代码无相对 beta.6 冻结快照的逻辑改动**。
- **发布后工作树（核对中与收尾后）**：- 03:49:12 预提交快照 → `ed2ea3f` 发布后核对：`PRECOMMIT_FILES=12582`、`CHANGED_NOW=0`、`MISSING_NOW=0`；`HEAD_FILES=868`、`HEAD_TREE_VS_PRECOMMIT_BLOB_MISMATCH=0`、`HEAD_FILES_NOT_IN_PRECOMMIT=0`。
- 收尾提交 A 之后（2026-12-19 04:17–04:20 +08）：`HEAD=a45d1f1027b0a6f874c70d1f049ccb3c6402ca62`；远端 `rust-rewrite` 同为 `a45d1f1…`；`git diff HEAD` 为空；`git status --porcelain` 仅 `?? docs/evidence/stage6/release/github-actions-rust-ci-a45d1f1.json`（lead 归档 CI A 证据，随后随提交 B 入库）。tag/release/资产未改动。
- **`verifier-report.md` 与 zip**：本地 `docs/evidence/stage6/verifier-report.md` 62,641 B / `E1D92D40F764616589CB80406DC9932A9E0E970AB2FDA7B57B81FF0610D45E5C`；zip 326 条目、`testzip=None`、3,691,230 B / `548AB838…`，zip 内 `evidence/stage6/verifier-report.md` 同哈希（`post_extra_checks.log`）。

## 7. 发现清单

| 编号 | 级别 | 发现 | 状态 / 建议 |
|---|---|---|---|
| MAJOR-1 | MAJOR | 发布 commit `ed2ea3f` 的 Rust CI run `50375507171` 失败：`dx-input` 测试 `null_injector_logs_release_and_recording_injector_records` 在 1024×768 runner 上 `abs_x=34936 ≠ 65535`，因测试未固定映射 `rect` 而读取真实虚拟桌面。属 test-only 环境依赖缺陷，产品代码/发布资产正确。 | **已按 fix-forward 处置**：收尾提交 A 在测试内加 `recording.set_rect(Some(desktop))`；新 CI run `50379988809` 结论 `success`（已通过）。不移动 tag、不改已发布资产。历史 run 失败如实保留。 |
| MAJOR-2 | MAJOR | 本地全门禁复跑时 `dx-session` 测试 `server_new_connection_replaces_old_and_resets_phone_state` 出现竞争性失败（`stage3_contract.rs:583` 的 `connected.len()==2` 断言先于第二路 `on_connected` 回调完成；失败时持有 `MutexGuard` 引发下一行 `PoisonError`）。非产品代码缺陷。 | **已按 fix-forward 处置**：收尾提交 A 将 `connected.len()==2` 并入 `wait_until` 条件（`stage3_contract.rs:580-585`）；新 CI run `50379988809` `success`（已通过）。 |
| OBS-P1 | OBS | 本地 annotated tag object `923da5b2…`（tagger 19:49:55Z 附近）与远端 API 创建的 annotated tag object `af30efa0…`（tagger 19:50:02Z）哈希不同；两者 tag 名、message `DroidExtend 3.0.0-beta.7` 相同，均 peel 到 `ed2ea3f`。 | 无行为影响；记录以备溯源。 |
| OBS-P2 | OBS | 发布后工作树新增 2 个未跟踪证据文件：`docs/evidence/stage6/release/auto-release-3.0.0-beta.7.json`（1,315 B）、`github-actions-rust-ci-ed2ea3f.json`（1,864 B）；`build-facts.json` 已跟踪。 | 已纳入收尾提交 A/B（见 §5.2/§6）；工作树最终干净。 |
| OBS-P3 | OBS | 发布 commit 含 161 个 `docs/evidence/stage6/**` 文件与 36 个非证据文件；其中 `tests/test_rust_settings_interop.py` fallback 顺带把 stage 5 更新为 6（test-only，OBS-B1）；验收报告与 `verifier-report.md` 均未改。 | 已记录；无需改动。 |
| OBS-P4 | OBS | GitHub Actions 在 `dx-input` lib 失败后中止后续 crate 测试（`dx-media`、`dx-protocol`、`dx-session`、`dx-shell`、`dx-update`、`xtask`、loopback 等未在该 run 执行）。 | 本地 `gates` 全量 36 suites/1174 tests 已通过；新 CI run `50379988809` 已完整执行 36 suites / 1174 tests（日志 63 条 test result 均 ok，合计 2348 passed / 0 failed / 0 ignored）（§5.2）。 |
| OBS-P5 | OBS | 首次 `auto_release` 失败的原因（`test_rust_session_interop.py` 缺 `touch` 键）与 Rust CI 失败是两起独立问题；前者为测试期望未跟上阶段 6 摘要，后者为测试夹具环境依赖。 | 均仅改测试；产品源码与已发布资产零改动。 |

## 8. 范围与限制

- verifier 未运行 `auto_release`、未改 tag/release/资产、未 commit/push；所有写操作仅限 `tools/tmp/stage6-verify/**` 与本报告。
- 发布页/资产/CI 结论来自 GitHub REST API 与独立下载字节核对（token 取自发布脚本配置，未输出）；本地 git 状态通过 `git` 命令核对。
- 未在 1024×768 等不同虚拟桌面环境本地复现 CI；MAJOR-1 根因通过 CI 日志精确数值（34936）、源码公式复算（1024×768→34936，2560×1600→87391→clamp 65535）与本地单测复跑交叉确认。
- 未独立重跑完整 Python `unittest discover`（发布执行者记录 345 tests OK）；verifier 独立复跑了 `tests.test_rust_session_interop`（22 OK）及阶段 6 的 `tests/test_touch_stage6.py`（27 OK）、`old_reference.py`（45 passed）与 `e2e_touch.py --loopback-only`（8/8 checks）。
- 收尾提交 A/B 的 CI 状态通过 GitHub API 查询最新 run（见 §5.2）；若报告落盘后 GitHub 重新运行/更新，以 API 为准。
- 本报告不替代阶段 6 主验证报告 `docs/evidence/stage6/verifier-report.md`；主报告及其 §12 发布 bump 核对保持原样。

## English Summary

**Verdict: PASS (with fix-forward; no unresolved BLOCKER/MAJOR).**

The GitHub prerelease `v3.0.0-beta.7` (release id `488400620`, tag `v3.0.0-beta.7`, `prerelease=true`, `draft=false`) points to release commit `ed2ea3f314dbbb98aafdecfbf13263257826ce6e` on `rust-rewrite`. The release body starts with exactly three beta-warning lines (`⚠️极度不建议更新该beta版`). All six assets match the local files, the GitHub API size/SHA-256 digest, and independently downloaded bytes (Setup `FB501D95…`, APK `7152853C…`, dx-app `E2AD969F…`, zh report `8FADF439…`, en report `30DCE366…`, evidence zip `548AB838…`); `latest` still resolves to `v2.4.9`. The pre-release test-only fix in `tests/test_rust_session_interop.py` (adding the stage-6 `touch` summary key and 14-key assertions) was independently rerun: 22 tests OK; `docs/evidence/stage6/verifier-report.md` remains unchanged (62,641 B, SHA-256 `E1D92D40…`) and matches the copy inside the zip.

Two test-only issues were found and handled by fix-forward without moving the tag or replacing any released asset:
1. **MAJOR-1 — Rust CI on release commit `ed2ea3f` failed** (run `50375507171`, job `155413265538`): `injector::tests::null_injector_logs_release_and_recording_injector_records` asserted `34936 == 65535` because the test left the mapping `rect` unset, so it read the real runner virtual desktop (1024×768 → `round(1023×65535/1919)=34936`), whereas this workstation (2560×1600) clamped to 65535 and passed locally. Product mapping code is correct; release assets are unaffected.
2. **MAJOR-2 — flaky test in local full-gate rerun**: `dx-session` test `server_new_connection_replaces_old_and_resets_phone_state` asserted `connected.len()==2` before the second `on_connected` callback completed, then poisoned the mutex.

Fix-forward commit A `a45d1f1027b0a6f874c70d1f049ccb3c6402ca62` (parent `ed2ea3f`, 10 files, +174/-40) contains only these two test-only fixes (4 lines in `dx-input/src/injector.rs` `mod tests`; 1 line in `dx-session/tests/stage3_contract.rs`) plus documentation/evidence backfill (6 docs + 2 release evidence JSON files); product source has zero diff. Its Rust CI run `50379988809` (job `155429725376`) is **success**: all 10 steps passed (fmt, clippy, tests, dx-app smoke, xtask), 63 `test result` lines all `ok` totaling **2,348 passed / 0 failed / 0 ignored** (1,174 tests run twice by `cargo test` and `xtask check`), and `xtask` reported `Result: PASS - 36 suites; 1174 passed; 0 failed; 0 ignored`. Both previously problematic tests passed. The tag, release, and all six assets remain unchanged and pointed at `ed2ea3f`.

Residual observations (no action required): local vs. remote annotated tag objects differ (`923da5b2…` vs. `af30efa0…`) but both peel to `ed2ea3f`; two untracked post-release evidence JSON files were archived into commit A; `tests/test_rust_settings_interop.py` fallback also updated stage 5→6 (test-only, previously OBS-B1); the historical CI failure on `ed2ea3f` remains documented as a failed run. At the time of writing, `HEAD` and remote `rust-rewrite` equal `a45d1f1`, `git diff HEAD` is empty, and only `docs/evidence/stage6/release/github-actions-rust-ci-a45d1f1.json` is awaiting archival in follow-up commit B (CI evidence/index only). Limits: the verifier did not run `auto_release`, did not move the tag or modify released assets, and did not rerun the complete Python discovery suite (lead reported 345 tests OK; verifier reran `tests.test_rust_session_interop` 22 OK and earlier stage-6 suites); the CI failure was reproduced by source arithmetic and CI log values rather than a local 1024×768 runner.