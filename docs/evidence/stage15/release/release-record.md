# Stage 15 Release Record — DroidExtend v3.2.1

状态：**发布后回填定稿**（2026-12-20 23:18 +08）。本文件为 `docs/evidence/stage15/release/` 的发布记录，记录 v3.2.1 的发布身份、6 个资产、CI 事实、回填范围与发布快照的关系。发布事实由 lead 在发布后经 GitHub API、本地 `git` 与真机探针核对，并回填于 `docs/阶段15-图标托盘激活与安装目录修复.md` §5.2、`docs/STAGE15_ICONS_TRAY_ACTIVATION_INSTALLER.en.md` §5.2、README/README.en、ADR-017、开发日志 §81.3 与 CHANGELOG §81.3。本文件与同目录 `github-*.json`、`ci-job-156263031851.log` 及 `docs/evidence/stage15/verifier-report.md` 为**发布后新增**，不在发布时的 `dist/Stage15-Evidence-and-Release.zip` 与 `MANIFEST.sha256` 内。

## 1 发布身份（GitHub API + 本地 git 核实）

| 项 | 值 |
|---|---|
| 版本 | 3.2.1（稳定正式版，非预发布，无 beta 三行警告；versionCode 81；`STAGE` 仍为历史值 7 / `gui-app-integration`） |
| release commit | `63a2e82fc1f79d517f1a0df83cb95ad81e5f0055`（短 `63a2e82`，父提交 `3c1b6d02fc6ca8a96cecdfa692e7bef86b656c05`；2026-12-20 23:07:20 +08） |
| commit 标题 | DroidExtend 3.2.1 — 阶段 15：修复窗口/托盘/文件图标、托盘后快捷方式激活与安装目录提示 |
| annotated tag | `v3.2.1`；tag 对象 `0abbd32afdb72aadc319d99376f26c6dfc13327e`（tagger `Void_Blank`，message `DroidExtend 3.2.1`，`1797779241 +0800` = 2026-12-20 23:07:21 +08）→ `63a2e82`；本地 `git cat-file -p v3.2.1` 一致 |
| release id | `490128562` |
| release URL | https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.1 |
| release name | `DroidExtend 3.2.1` |
| 状态 | `draft=false`、`prerelease=false`（正文无 beta 警告三行） |
| created_at / published_at | `2026-12-20T15:07:43Z` / `2026-12-20T15:07:53Z`（23:07:43 / 23:07:53 +08） |
| latest | `v3.2.1`（`/releases/latest` 返回 v3.2.1 / id `490128562`；v3.2.0、v3.1.0、v3.0.2、v3.0.1、v3.0.0、v2.4.9 保留可回退，不再为 `latest`） |
| target_commitish | `63a2e82fc1f79d517f1a0df83cb95ad81e5f0055` |
| 远端分支 | `rust-rewrite` = `63a2e82`（发布提交即远端分支头；回填提交为 docs-only，见 §5） |
| 发布正文 | `dist/notes-3.2.1.release.md`（27,285 B，SHA-256 `ebc57e0cc9534a7be7c6922e751877e7ee238e8ed097cbf9d1121f26b55946c3`；自动追加 `### 校验` 表 6 行）；API 正文 22,546 字符；校验表各行大小/SHA-256 与 6 资产 API digest 及本地文件逐一一致 |

## 2 已发布资产（6 个；API size / sha256 与本地逐一一致，全部 `uploaded`）

| 资产 | 字节 | SHA-256 | 本地对应 |
|---|---|---|---|
| `DroidExtend-Setup-3.2.1.exe` | 28,328,685 | `f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32` | `dist/DroidExtend-Setup-3.2.1.exe`（22:34 冻结，内嵌 22:32 定稿 README 快照；Inno 带时间戳不可字节复现，发布后未重建） |
| `DroidExtend.apk` | 157,987 | `cc5756684c433009cc57429a97f1c9072e6d594ce3646cefc7733d6b52ccc45d` | `dist/DroidExtend.apk`（versionCode 81 / 3.2.1；Android 侧仅版本号 bump；已 `adb install -r` 到手机 `d1de99c4`） |
| `dx-app-3.2.1.exe` | 5,522,944 | `8789a59d3da8eb8241907a6133ac83aa51660f146a91d310ee5b556520a3c407` | `dist/dx-app-3.2.1.exe`（21:50:56 重建，`--version` = `DroidExtend 3.2.1 (stage 7: gui-app-integration)`，内嵌 D 图标资源） |
| `Stage15-AcceptanceReport-zh.md` | 45,271 | `aeefffceb00ca71d01cbd5e1e90cd609c6c272f89e5fa1eae8337b0c4b4acbf1` | `dist/Stage15-AcceptanceReport-zh.md`（发布时快照；docs 工作树版本为发布后回填版） |
| `Stage15-AcceptanceReport-en.md` | 48,958 | `d59072f82a825e82c1d44375bc1df95bd48464b4887bdac8adb140e6466ac132` | `dist/Stage15-AcceptanceReport-en.md`（发布时快照；docs 工作树版本为发布后回填版） |
| `Stage15-Evidence-and-Release.zip` | 34,644,049 | `9bd1eb2e6344f68530e7438fc2b1dbe385d4c59276af19872381a0a0ca137261` | `dist/Stage15-Evidence-and-Release.zip`（发布时快照） |

ZIP 由 `docs/evidence/stage15/scripts/build_stage15_archive.py` 生成（确定性：条目排序、1980-01-01 固定时间戳、`MANIFEST.sha256`）：223 条目 = 219 载荷文件（38,329,364 B）+ `EVIDENCE-INDEX.md` + `INVENTORY.txt` + `SUMMARY.md` + `MANIFEST.sha256`（222 项清单）；校验 `testzip` 通过、0 缺失/多余/错误。ZIP 内为发布前快照（含 `release/README.md`、`release/README.en.md`、`release/rust-README.md`、`release/rust-README.en.md`、`release/notes-3.2.1.release.md`、发布前报告 45,271 / 48,958 B、`verifier-report.md` 59,793 B / `23836373…`、`EVIDENCE-INDEX.md`、`INVENTORY.txt`、`SUMMARY.md`），**发布后未改写**。

## 3 CI 事实（一次通过，无需 fix-forward）

| 项 | 值 |
|---|---|
| workflow | `Rust CI`（唯一 job `Rust baseline (fmt, clippy, test, xtask)`） |
| 发布提交 run | [`50641673379`](https://github.com/Blank2007/DroidExtend/actions/runs/50641673379)，head `63a2e82`，`2026-12-20T15:07:41Z`–`15:11:50Z`（23:07:41–23:11:50 +08） |
| 发布提交结论 | **success**（`completed success`）；job `156263031851` 11 步全部 success：Set up job、Checkout、Install pinned Rust toolchain、Check formatting、Lint (clippy, warnings are errors)、Build and run tests、Minimal dx-app binary smoke、xtask version/consistency/hash、xtask build/release dry-run plans、xtask check full workspace tests、Post checkout、Complete job |
| 修复提交 | 无（发布提交一次通过；3.2.0 的 `50604604707` failure → `4819fd4` 后 `50606353692` success 保持不变） |
| 对发布的影响 | tag `v3.2.1`、发布提交 `63a2e82` 与 6 个资产均未变化 |

## 4 回填与快照关系

- 发布后只回填 docs 侧：两份验收报告 §5.2/顶部/§1.2/§8、`docs/evidence/stage15/release/`（本文件、`github-*.json`、`ci-job-156263031851.log`）、`docs/evidence/stage15/verifier-report.md`（verifier 定稿，59,793 B / `238363739cf5496ffd67f38b351a56014a74dbd2fc6b71512d26b431e44b058a`）、ADR-017（中英）、开发日志 §81.3、CHANGELOG §81.3、README/README.en 阶段 15 段。
- **未改写**已发布的 `dist/Stage15-AcceptanceReport-{zh,en}.md`（45,271 / 48,958 B，哈希见 §2）、`dist/Stage15-Evidence-and-Release.zip`（34,644,049 B / `9bd1eb2e6344f68530e7438fc2b1dbe385d4c59276af19872381a0a0ca137261`）、`dist/notes-3.2.1.release.md`（27,285 B / `ebc57e0cc9534a7be7c6922e751877e7ee238e8ed097cbf9d1121f26b55946c3`）与 ZIP 内 `MANIFEST.sha256`；`dist/` 快照与发布时完全一致。
- 发布后新增的证据文件不在 ZIP/MANIFEST 内，见 §6。
- 边界如实记录：40 分钟稳定性按用户要求（缩短测试时间）未重跑，沿用阶段 13 的 1260 s / 2400 s 提前结束记录，不做 PASS 声明；升级测试为 `D:\DroidExtend`（用户 3.2.0 安装）经最终 Setup `/SILENT` 真机升级 17/17（首轮未加 `UsePreviousTasks=no` 为 16/17，修复后 17/17）；真实 UAC 交互向导与干净机安装未单独演练（verifier OBS-1）；用户所指“不知名目录”尚未确认具体路径，需向用户追问。

## 5 回填提交记录

| 项 | 值 |
|---|---|
| 回填提交 | `c8f268d64169060d17cbc6820cc7099693fd32f5`（docs-only；回填 3.2.1 发布事实、CI 结果与发布记录；父提交 `63a2e82`） |
| 回填范围 | 2 份验收报告（§5.2、顶部、§1.2、§8）、`docs/evidence/stage15/verifier-report.md`、`docs/evidence/stage15/release/`（本文件 + API 快照 + CI 日志）、ADR-017（中英）、开发日志/CHANGELOG §81.3、README/README.en 阶段 15 段 |
| dist 快照 | 未改写（7 个发布文件哈希与发布时一致，见 §2/§4） |
| 说明 | 回填提交哈希由紧随其后的 docs-only follow-up 提交填入本文件与报告 §5.2；`dist/` 与 ZIP 保持发布时快照 |

## 6 发布后新增证据文件（不在 ZIP/MANIFEST 内）

| 文件 | 说明 |
|---|---|
| `release/release-record.md` | 本文件 |
| `release/github-release-api.json` | `GET /repos/Blank2007/DroidExtend/releases/tags/v3.2.1` 原始响应（23:12 +08 取得） |
| `release/github-latest-api.json` | `GET /repos/Blank2007/DroidExtend/releases/latest` 响应（`latest` = v3.2.1 / id `490128562`） |
| `release/github-runs-api.json` | 最近 `Rust CI` runs 列表响应 |
| `release/github-ci-jobs-50641673379.json` | 发布提交 run 的 jobs/steps 响应（success，11 步全过） |
| `release/ci-job-156263031851.log` | 发布提交 run 的 job 日志（385,795 B；核对 11 步全 success） |
