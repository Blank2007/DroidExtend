# Stage 16 Release Record — DroidExtend v3.2.2

状态：**发布后回填定稿**（2026-12-21 02:50 +08；发布后 CI 补记 03:06 +08）。本文件为 `docs/evidence/stage16/release/` 的发布记录，记录 v3.2.2 的发布身份、6 个资产、CI 事实、回填范围与发布快照的关系。发布事实由 lead 在发布后经 GitHub API、本地 `git` 与真机探针核对，并回填于 `docs/阶段16-修复跨重启后虚拟屏无法启用与错误信息.md` §5.2、`docs/STAGE16_FIX_CROSS_REBOOT_VDD_ENABLE_AND_ERRORS.en.md` §5.2、README/README.en、ADR-018、开发日志 §82.3 与 CHANGELOG §82.3。本文件与同目录 `github-*.json`、`ci-job-156333349745.log` 及 `docs/evidence/stage16/verifier-report.md` 为**发布后新增**，不在发布时的 `dist/Stage16-Evidence-and-Release.zip` 与 `MANIFEST.sha256` 内。

## 1 发布身份（GitHub API + 本地 git 核实）

| 项 | 值 |
|---|---|
| 版本 | 3.2.2（稳定正式版，非预发布，无 beta 三行警告；versionCode 82；`STAGE` 仍为历史值 7 / `gui-app-integration`） |
| release commit | `18782e78e37eaababd2d1d8dc064b34ce07a2875`（短 `18782e7`，父提交 `d6c173eb2036335d20742cd506e2569da5d76bd4`；2026-12-21 02:36:22 +08） |
| commit 标题 | DroidExtend 3.2.2 — 阶段 16：修复跨重启后虚拟屏无法启用与错误信息 |
| annotated tag | `v3.2.2`；tag 对象 `10de82c0ff034d319bfc5c7a0b1b0badb5edded9`（tagger `Void_Blank`，message `DroidExtend 3.2.2`，`1797791782 +0800` = 2026-12-21 02:36:22 +08）→ `18782e7`；本地 `git cat-file -p v3.2.2` 一致 |
| release id | `490295141` |
| release URL | https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.2 |
| release name | `DroidExtend 3.2.2` |
| 状态 | `draft=false`、`prerelease=false`（正文无 beta 警告三行） |
| created_at / published_at | `2026-12-20T18:36:35Z` / `2026-12-20T18:36:43Z`（02:36:35 / 02:36:43 +08） |
| latest | `v3.2.2`（`/releases/latest` 返回 v3.2.2 / id `490295141`；v3.2.1、v3.2.0、v3.1.0、v3.0.2、v3.0.1、v3.0.0、v2.4.9 保留可回退，不再为 `latest`） |
| target_commitish | `18782e78e37eaababd2d1d8dc064b34ce07a2875` |
| 远端分支 | `rust-rewrite` = `18782e7`（发布提交即远端分支头；回填提交为 docs-only，见 §5） |
| 发布正文 | `dist/notes-3.2.2.release.md`（21,671 B，SHA-256 `79930d26aa408365154f2c5af76061c8e57684f903ff590b5a360c01e23fae4a`；自动追加 `### 校验` 表 6 行）；API 正文 18,220 字符；校验表各行大小/SHA-256 与 6 资产 API digest 及本地文件逐一一致 |

## 2 已发布资产（6 个；API size / sha256 与本地逐一一致，全部 `uploaded`）

| 资产 | 字节 | SHA-256 | 本地对应 |
|---|---|---|---|
| `DroidExtend-Setup-3.2.2.exe` | 28,338,063 | `0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697` | `dist/DroidExtend-Setup-3.2.2.exe`（02:17:28 冻结，内嵌定稿 README 快照；Inno 带时间戳不可字节复现，发布后未重建） |
| `DroidExtend.apk` | 157,987 | `4f679f7bb6b2f418d043636079bb4e5f244eaebb8cc7f451da2735fa2de26d99` | `dist/DroidExtend.apk`（versionCode 82 / 3.2.2；Android 侧仅版本号 bump；已 `adb install -r` 到手机 `d1de99c4`） |
| `dx-app-3.2.2.exe` | 5,573,632 | `50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649` | `dist/dx-app-3.2.2.exe`（`--version` = `DroidExtend 3.2.2 (stage 7: gui-app-integration)`；含 vdd 回退、OEM 解码与完整错误链） |
| `Stage16-AcceptanceReport-zh.md` | 42,170 | `5add093191d72eb230c1b894100db6877fba6b40ca04cbbb18dfc2c439d8a2e7` | `dist/Stage16-AcceptanceReport-zh.md`（发布时快照；docs 工作树版本为发布后回填版） |
| `Stage16-AcceptanceReport-en.md` | 45,220 | `50ca2a72005085ee5b60d57a39f2f80d0bf088740aa0be652a6915f51e2651d9` | `dist/Stage16-AcceptanceReport-en.md`（发布时快照；docs 工作树版本为发布后回填版） |
| `Stage16-Evidence-and-Release.zip` | 21,469,394 | `b5e92a260debbdc0b63a13e9743177466e4e6e9ddc708c6715a2930d4d395742` | `dist/Stage16-Evidence-and-Release.zip`（发布时快照） |

ZIP 由 `docs/evidence/stage16/scripts/build_stage16_archive.py` 生成（确定性：条目排序、1980-01-01 固定时间戳、`MANIFEST.sha256`）：179 条目 = 175 载荷文件（25,191,887 B）+ `EVIDENCE-INDEX.md` + `INVENTORY.txt` + `SUMMARY.md` + `MANIFEST.sha256`（178 项清单）；校验 `testzip` 通过、0 缺失/多余/错误。ZIP 内为发布前快照（含 `release/README.md`、`release/README.en.md`、`release/rust-README.md`、`release/rust-README.en.md`、`release/notes-3.2.2.release.md`、发布前报告 42,170 / 45,220 B、`verifier-report.md` 42,716 B / `82fe64eb…`、`EVIDENCE-INDEX.md`、`INVENTORY.txt`、`SUMMARY.md`），**发布后未改写**。

## 3 CI 事实（发布提交一次通过；发布后 docs 回填提交曾触发既有安装测试竞态，已修复并通过）

| 项 | 值 |
|---|---|
| workflow | `Rust CI`（唯一 job `Rust baseline (fmt, clippy, test, xtask)`） |
| 发布提交 run | [`50664141996`](https://github.com/Blank2007/DroidExtend/actions/runs/50664141996)，head `18782e7`，`2026-12-20T18:36:35Z`–`18:40:54Z`（02:36:35–02:40:54 +08） |
| 发布提交结论 | **success**（`completed success`）；job `156333349745` 11 步全部 success：Set up job、Checkout、Install pinned Rust toolchain、Check formatting、Lint (clippy, warnings are errors)、Build and run tests、Minimal dx-app binary smoke、xtask version/consistency/hash、xtask build/release dry-run plans、xtask check full workspace tests、Post checkout、Complete job；job 日志末尾 `Result: PASS - 39 suites; 1473 passed; 0 failed; 4 ignored` |
| 发布提交修复 | 无（发布提交一次通过；3.2.0 的 `50604604707` failure → `4819fd4` 后 `50606353692` success、3.2.1 的 `50641673379` success 保持不变） |
| 发布后 docs 回填提交 run | [`50665680458`](https://github.com/Blank2007/DroidExtend/actions/runs/50665680458)，head `06b761a`（回填提交），`2026-12-20T18:51:13Z`–`18:54:48Z`（02:51:13–02:54:48 +08） |
| 发布后 docs 回填提交结论 | **failure**：fmt/clippy 通过；唯一失败为既有 flaky 测试 `dx-update::install::tests::run_installer_waits_for_pid_runs_installer_with_args_restarts_and_cleans_up`（`panicked at dx-update\src\install.rs:536:9: script should delete itself`；测试在日志出现 `done` 后立即断言脚本已自删，而 PowerShell 在写 `done` 之后才执行 `Remove-Item` 删除自身，存在竞态；44 passed / 1 failed / 4 ignored）。与发布提交 `18782e7` 及 6 个资产无关 |
| 测试修复提交 | `285af4bd8a7a441db012c1561f3f1de0954567eb`（`test: 修复安装交接测试对脚本自删的竞态`，仅改测试：`done` 后最多轮询 15 s 等待脚本消失；本地连续 5 次 `cargo test -p dx-update` 均 45 passed / 0 failed / 4 ignored，fmt/clippy 通过） |
| 测试修复提交 run | [`50666766256`](https://github.com/Blank2007/DroidExtend/actions/runs/50666766256)，head `285af4b`，`2026-12-20T19:01:23Z`–`19:04:45Z`（03:01:23–03:04:45 +08）**completed success**；job `156341553926` 11 步全部 success，`xtask check` 日志末尾 `Result: PASS - 39 suites; 1473 passed; 0 failed; 4 ignored` |
| 对发布的影响 | tag `v3.2.2`、发布提交 `18782e7` 与 6 个资产均未变化；测试修复与后续 docs 补记提交只影响分支，不改写已发布二进制、报告快照或 ZIP |

## 4 回填与快照关系

- 发布后只回填 docs 侧：两份验收报告 §5.2/顶部/§1.2/§4.2/§8、`docs/evidence/stage16/release/`（本文件、`github-*.json`、`ci-job-156333349745.log`）、`docs/evidence/stage16/verifier-report.md`（verifier 定稿，42,716 B / `82fe64eb5770adb4d38e9dcc1ba7fd9bdb40ec87e728184e03a9c2bf5503d08a`）、ADR-018（中英）、开发日志 §82.3、CHANGELOG §82.3、README/README.en/rust README 阶段 16 段。
- **未改写**已发布的 `dist/Stage16-AcceptanceReport-{zh,en}.md`（42,170 / 45,220 B，哈希见 §2）、`dist/Stage16-Evidence-and-Release.zip`（21,469,394 B / `b5e92a260debbdc0b63a13e9743177466e4e6e9ddc708c6715a2930d4d395742`）、`dist/notes-3.2.2.release.md`（21,671 B / `79930d26aa408365154f2c5af76061c8e57684f903ff590b5a360c01e23fae4a`）与 ZIP 内 `MANIFEST.sha256`；`dist/` 快照与发布时完全一致。
- 发布后新增的证据文件不在 ZIP/MANIFEST 内，见 §6。
- 边界如实记录：40 分钟稳定性按用户要求（缩短测试时间）未重跑，沿用阶段 13 的 1260 s / 2400 s 提前结束记录，不做 PASS 声明；提权扩展屏探针 21/21（`fallback_used=False`，同一次开机内 `pnputil` 直接成功；跨重启 1167 场景由另行真机验证 + 7 个新增单测/集成测试覆盖，verifier MINOR-1）；全量镜像 e2e 163/163（minor1 首轮 18/22 因用户真实自启计划任务 `\DroidExtend`，经 admin_service 备份并临时移除后重跑 22/22 并恢复任务）；安装器 3.2.1→3.2.2 静默升级 20/20（Setup `/SILENT /NORESTART` 覆盖 `D:\DroidExtend`，用时 2.70 s；verifier 另观测到安装器 post-install 的 `RemoveAutostartEntries` 移除了 02:09 恢复的 `\DroidExtend` 任务，`settings.json` 保留 `autostart=true`，下次启动会自动重建，任务 XML 备份在 `docs/evidence/stage16/e2e/DroidExtend-task-backup.xml`）。

## 5 回填提交记录

| 项 | 值 |
|---|---|
| 回填提交 | `06b761a5b6ffdecedd1388211b286acf6c160935`（docs-only；回填 3.2.2 发布事实、CI 结果与发布记录；父提交 `18782e7`） |
| 回填范围 | 2 份验收报告（§5.2、顶部、§1.2、§4.2、§8）、`docs/evidence/stage16/release/`（本文件 + API 快照 + CI 日志）、ADR-018（中英）、开发日志/CHANGELOG §82.3、README/README.en/rust README 阶段 16 段 |
| dist 快照 | 未改写（7 个发布文件哈希与发布时一致，见 §2/§4） |
| follow-up 提交 | `21b7d80e5b8a2d98682ad9fe326946a78ab5c2aa`（`docs: 在阶段16发布记录中记录回填提交`；仅填回填提交哈希） |
| 发布后 CI 修复提交 | `285af4bd8a7a441db012c1561f3f1de0954567eb`（`test: 修复安装交接测试对脚本自删的竞态`；仅改 `rust/dx-update/src/install.rs` 测试，不改产品代码；run `50666766256` success） |
| 发布后 docs 补记提交 | `39d80e5397108c130e0281c02b64027ae9c20020@`（清理回填哈希尾部多余字符；在 §5.2、本记录与 `release/` 中补记发布后 CI 竞态修复；docs-only） |
| 说明 | 回填提交哈希由紧随其后的 docs-only follow-up 提交填入本文件与报告 §5.2；`dist/` 与 ZIP 保持发布时快照 |

## 6 发布后新增证据文件（不在 ZIP/MANIFEST 内）

| 文件 | 说明 |
|---|---|
| `release/release-record.md` | 本文件 |
| `release/github-release-api.json` | `GET /repos/Blank2007/DroidExtend/releases/tags/v3.2.2` 原始响应 |
| `release/github-latest-api.json` | `GET /repos/Blank2007/DroidExtend/releases/latest` 响应（`latest` = v3.2.2 / id `490295141`） |
| `release/github-runs-api.json` | 最近 `Rust CI` runs 列表响应 |
| `release/github-ci-run-50664141996.json` | 发布提交 run 详情响应（completed success） |
| `release/github-ci-jobs-50664141996.json` | 发布提交 run 的 jobs/steps 响应（job `156333349745`，11 步全 success） |
| `release/ci-job-156333349745.log` | 发布提交 run 的 job 日志（388,165 B；含 `Result: PASS - 39 suites; 1473 passed; 0 failed; 4 ignored`） |
| `release/github-ci-run-50665680458.json`、`release/github-ci-jobs-50665680458.json`、`release/ci-job-156338200348.log` | 发布后 docs 回填提交 run 的详情、jobs 与 job 日志（193,332 B；含唯一失败 `script should delete itself`） |
| `release/github-ci-run-50666766256.json`、`release/github-ci-jobs-50666766256.json`、`release/ci-job-156341553926.log` | 测试修复提交 run 的详情、jobs 与 job 日志（383,891 B；11 步全 success，含 `Result: PASS - 39 suites; 1473 passed; 0 failed; 4 ignored`） |
