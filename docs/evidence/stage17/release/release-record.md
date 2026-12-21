# Stage 17 Release Record — DroidExtend v3.3.0

状态：**发布后回填定稿**（2026-12-22 03:50 +08）。本文件为 `docs/evidence/stage17/release/` 的发布记录，记录 v3.3.0 的发布身份、6 个资产、CI 事实、回填范围与发布快照的关系。发布事实由 lead 在发布后经 GitHub API、本地 `git` 与归档校验核对，并回填于 `docs/STAGE17_ACCEPTANCE_REPORT.md` / `.en.md` §5.2、`开发日志.md` §83.3 与 `CHANGELOG.en.md` §83.3。本文件与同目录 `github-*.json`、`ci-job-157054796257.log` 为**发布后新增**，不在发布时的 `dist/Stage17-Evidence-and-Release.zip` 与 `MANIFEST.sha256` 内。

## 1 发布身份（GitHub API + 本地 git 核实）

| 项 | 值 |
|---|---|
| 版本 | 3.3.0（稳定正式版，非预发布，无 beta 三行警告；versionCode 84；`STAGE` 仍为历史值 7 / `gui-app-integration`；`APP_DATE=2026-12-22`） |
| release commit | `52325319ad674ecd4635203608d47ac98e0e8fdf`（短 `5232531`，父提交 `8a773182261933a38783e7a116496da9f4107eb9`；2026-12-22 03:33:36 +08） |
| commit 标题 | DroidExtend 3.3.0 — 阶段 17：主界面实时指标与采集显卡切换、触摸关闭卡顿修复、Android 自动退出与 NVIDIA 控制面板说明 |
| annotated tag | `v3.3.0`；tag 对象 `8c0d1f7c60e4fab143b151f7095be7429bc480d8`（tagger `Void_Blank`，message `DroidExtend 3.3.0`，`1797881616 +0800` = 2026-12-22 03:33:36 +08）→ `5232531`；本地 `git cat-file -p v3.3.0` 一致 |
| release id | `491732746` |
| release URL | https://github.com/Blank2007/DroidExtend/releases/tag/v3.3.0 |
| release name | `DroidExtend 3.3.0` |
| 状态 | `draft=false`、`prerelease=false`（正文无 beta 警告三行） |
| created_at / published_at | `2026-12-21T19:33:48Z` / `2026-12-21T19:33:56Z`（2026-12-22 03:33:48 / 03:33:56 +08） |
| latest | `v3.3.0`（`/releases/latest` 返回 v3.3.0 / id `491732746`；v3.2.2、v3.2.1、v3.2.0、v3.1.0、v3.0.2、v3.0.1、v3.0.0、v2.4.9 保留可回退，不再为 `latest`） |
| target_commitish | `52325319ad674ecd4635203608d47ac98e0e8fdf` |
| 远端分支 | `rust-rewrite` = `5232531`（发布提交即远端分支头；回填提交为 docs-only，见 §5） |
| 发布正文 | `dist/notes-3.3.0.release.md`（29,826 B，SHA-256 `ba0e35521898fa7f1bc2a15a0d7ccf5be3add373b35be607d31a30ba0d80bd41`；自动追加 `### 校验` 表 6 行）；API 正文 24,875 字符；校验表各行大小/SHA-256 与 6 资产 API digest 及本地文件逐一一致 |

## 2 已发布资产（6 个；API size / sha256 与本地逐一一致，全部 `uploaded`）

| 资产 | 字节 | SHA-256 | 本地对应 |
|---|---|---|---|
| `DroidExtend-Setup-3.3.0.exe` | 28,378,688 | `430cbc9427981d62232c518b5b3a87ce21addfabb7c25cbd156e42bc54b4464a` | `dist/DroidExtend-Setup-3.3.0.exe`（03:10:42 冻结，内嵌最终 exe `219a782a…`、APK vc84 `d34c8763…`、定稿 README.md、`LICENSE`（MITNC-1.0）与 `第三方组件许可.txt`；Inno 带时间戳不可字节复现，发布后未重建） |
| `DroidExtend.apk` | 162,083 | `d34c8763cf354c1fc1dfe9d6c14d6814167a7a502813ea79d31bb3c2ecf4907c` | `dist/DroidExtend.apk`（versionCode 84 / 3.3.0；因 `Terms.java` 许可文案变更在 03:07 重建；APK 未再安装到真机，前序 vc84 `e8254f4d…` 已在手机 `d1de99c4` 实测） |
| `dx-app-3.3.0.exe` | 5,668,352 | `219a782a61cefd238fcfc992d5925ee62ba1d0449a99051d190c428ffb71187b` | `dist/dx-app-3.3.0.exe`（03:07:50 构建；含 17b 三项、MITNC 许可文案与 `APP_DATE=2026-12-22`；`--version` = `DroidExtend 3.3.0 (stage 7: gui-app-integration)`） |
| `Stage17-AcceptanceReport-zh.md` | 29,194 | `eab22738033003a20f7af803e5a84a331c520eb3832381829ff99c7dbc08f09f` | `dist/Stage17-AcceptanceReport-zh.md`（发布时快照；docs 工作树版本为发布后回填版） |
| `Stage17-AcceptanceReport-en.md` | 31,359 | `187590a69b95e04ff424c66ffa86659807a0bdb705e4f19f23e43037a0fc76fb` | `dist/Stage17-AcceptanceReport-en.md`（发布时快照；docs 工作树版本为发布后回填版） |
| `Stage17-Evidence-and-Release.zip` | 18,468,196 | `b146856072a199502a31b7bcc9c1db5134ae60172aa590911d76e3139109580a` | `dist/Stage17-Evidence-and-Release.zip`（发布时快照） |

ZIP 由 `docs/evidence/stage17/scripts/build_stage17_archive.py` 生成（确定性：条目排序、1980-01-01 固定时间戳、`MANIFEST.sha256`）：198 条目 = 194 个载荷文件（22,322,922 B：`docs/evidence/stage17/` 191 文件含 `release/PRE-RELEASE-NOTE.md` + 2 份验收报告 + `dist/notes-3.3.0.release.md`）+ `EVIDENCE-INDEX.md` + `SUMMARY.md` + `INVENTORY.txt` + `MANIFEST.sha256`（195 行清单，含 MANIFEST 自身）；校验 `testzip` 通过、0 缺失/多余/错误。ZIP 内为发布前快照（含 `release/PRE-RELEASE-NOTE.md`、发布前报告 29,194 / 31,359 B、`EVIDENCE-INDEX.md`、`INVENTORY.txt`、`SUMMARY.md`、`MANIFEST.sha256` 与 `repo/` 冻结源文件快照），**发布后未改写**。

## 3 CI 事实（发布提交一次通过）

| 项 | 值 |
|---|---|
| workflow | `Rust CI`（唯一 job `Rust baseline (fmt, clippy, test, xtask)`） |
| 发布提交 run | [`50881730337`](https://github.com/Blank2007/DroidExtend/actions/runs/50881730337)，head `5232531`，`2026-12-21T19:33:48Z`–`19:37:33Z`（03:33:48–03:37:33 +08） |
| 发布提交结论 | **success**（`completed success`）；job `157054796257` 12 步全部 success：Set up job、Checkout、Install pinned Rust toolchain、Check formatting、Lint (clippy)、Build and run tests、Minimal dx-app binary smoke、xtask version/consistency/hash、xtask build/release dry-run plans、xtask check（version gates + full workspace tests）、Post checkout、Complete job；job 日志 391,839 B，末尾 `Result: PASS - 39 suites; 1492 passed; 0 failed; 4 ignored` |
| 发布提交修复 | 无（发布提交一次通过；3.2.2 的 `50664141996` success 保持不变） |
| 对发布的影响 | tag `v3.3.0`、发布提交 `5232531` 与 6 个资产均未变化；发布后回填只改 docs，不改写已发布二进制、报告快照或 ZIP |

## 4 回填与快照关系

- 发布后只回填 docs 侧：两份验收报告 §5.2/§5.1/DoD 行、`docs/evidence/stage17/release/`（本文件、`github-*.json`、`ci-job-157054796257.log`）、`开发日志.md` §83.3 与 `CHANGELOG.en.md` §83.3。
- `dist/` 下 6 个发布文件、`dist/notes-3.3.0.release.md`、`docs/evidence/stage17/repo/` 源文件快照、`EVIDENCE-INDEX.md` / `SUMMARY.md` / `INVENTORY.txt` / `MANIFEST.sha256` 与 ZIP 均保持发布时快照，未改写。
- 本机 `D:\DroidExtend` 仍为 3.2.2（未静默升级）；用户可运行 `dist/DroidExtend-Setup-3.3.0.exe` 或程序内「检查更新」升级。
- 测试边界（如实记录）：全量 mirror e2e 163/163 与 `verify_330b` 46/46 在 vc83 中间 exe `fcdebe87…` 上通过；17b 真机实测（AMD+AMF 采集、采集显卡跟随、Android 5 s 自动退出）与用户实测在 `C89D4D64…` + vc84 上完成；最终许可构建 `219a782a…` / APK `d34c8763…` 未再真机；40 分钟稳定性未重跑；按用户要求停止测试并直接发版，未另派独立 verifier。

## 5 回填提交记录

| 项 | 值 |
|---|---|
| 回填提交 | `624811edbf3394f53874b739870398805fd2afa0`（短 `624811e`，docs-only；回填 3.3.0 发布事实、发布记录与 API/CI 快照；父提交 `5232531`） |
| 回填范围 | 2 份验收报告（§5.2、§5.1、DoD 行 19/20）、`docs/evidence/stage17/release/`（本文件 + API 快照 + CI 日志）、开发日志 §83.3、CHANGELOG §83.3 |
| 发布后 CI | docs-only 回填提交未命中 `Rust CI` 的 `paths` 过滤（仅 `rust/**`、`android/**`、`tools/installer/DroidExtend.iss` 等），**未触发新 run**；`Rust CI` 最近一次 run 仍为发布提交 `50881730337` success |
| dist 快照 | 未改写（6 个发布文件与 notes 哈希与发布时一致，见 §2） |
| follow-up 提交 | 紧随回填提交 `624811e` 之后的 docs-only 补记提交（仅把回填提交哈希与发布后 CI 说明写入本文件与两份验收报告；其哈希见分支历史） |
| 说明 | 回填提交哈希由紧随其后的 docs-only follow-up 提交填入本文件与报告 §5.2；`dist/` 与 ZIP 保持发布时快照 |

## 6 发布后新增证据文件（不在 ZIP/MANIFEST 内）

| 文件 | 说明 |
|---|---|
| `release/release-record.md` | 本文件 |
| `release/github-release-api.json` | `GET /repos/Blank2007/DroidExtend/releases/tags/v3.3.0` 原始响应 |
| `release/github-latest-api.json` | `GET /repos/Blank2007/DroidExtend/releases/latest` 响应（`latest` = v3.3.0 / id `491732746`） |
| `release/github-runs-api.json` | 最近 `Rust CI` runs 列表响应 |
| `release/github-ci-run-50881730337.json` | 发布提交 run 详情响应（completed success） |
| `release/github-ci-jobs-50881730337.json` | 发布提交 run 的 jobs/steps 响应（job `157054796257`，12 步全 success） |
| `release/ci-job-157054796257.log` | 发布提交 run 的 job 日志（391,839 B；含 `Result: PASS - 39 suites; 1492 passed; 0 failed; 4 ignored`） |
