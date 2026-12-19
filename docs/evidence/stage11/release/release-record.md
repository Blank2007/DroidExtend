# Stage 11 Release Record — DroidExtend v3.0.1

状态：**发布后回填定稿**（2026-12-19 18:25 +08）。本文件为 `docs/evidence/stage11/release/` 的发布记录，记录 v3.0.1 的发布身份、6 个资产、CI 事实、修复提交及与发布时快照的关系。发布事实由 lead 提供、独立验证员于 18:00–18:18 经 GitHub API 只读核对（并写入 `verifier-report.md` §10.1，18:20 附录），同步回填于 `docs/阶段11-构建发版迁移与3.0.1.md` §5.2 与同目录 `README.md` 的「发布后回填」节。

## 1 发布身份（GitHub API 核实）

| 项 | 值 |
|---|---|
| 版本 | 3.0.1（稳定小版本，非预发布，无 beta 三行警告） |
| release commit | `0278e50e324c81adb9caa6612dc0354e50f68b56`（短 `0278e50`） |
| commit 时间 | 2026-12-19 17:51:41 +08 |
| commit 标题 | DroidExtend 3.0.1 — 阶段 11：工具链迁入 Rust、移除 Python 开发工具，并修复镜像分辨率与设置页状态同步 |
| annotated tag | `v3.0.1` 对象 `7102ef1b0dce93b2fc1d57f7f132a9552b5ff6c0` → commit `0278e50e324c81adb9caa6612dc0354e50f68b56` |
| tag 说明 | 远端 `git ls-remote origin refs/tags/v3.0.1` 确认对象 `7102ef1b…`；本地 `refs/tags/v3.0.1` 对象为 `4468fc025f90c3b08890920bee0f9577a8cd8152`，指向同一 commit，仅标签元数据不同 |
| release id | `488964569` |
| release URL | https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.1 |
| release name | `DroidExtend 3.0.1` |
| 状态 | `draft=false`、`prerelease=false` |
| published_at | `2026-12-19T09:52:04Z`（17:52:04 +08） |
| latest | `v3.0.1`（`/releases/latest` 返回同一 URL/tag；v2.4.9 保留但不再 latest） |
| target_commitish | `0278e50e324c81adb9caa6612dc0354e50f68b56` |
| 发布正文 | `dist/notes-3.0.1.release.md`（32,413 B，134 行，17:27:55，SHA-256 `1F9ED244275080015EB7F08816F65E3DF7DF45750ED599AF9435EE07A173FD9E`）+ 自动追加 `### 校验` 表（6 资产）；API 正文 27,069 字符、144 行，校验表与 6 资产 API digest 及本地文件逐一一致 |

## 2 已发布资产（6 个；API size / sha256 与本地逐一一致）

| 资产 | 字节 | SHA-256 | 本地对应 |
|---|---|---|---|
| `DroidExtend-Setup-3.0.1.exe` | 28,167,575 | `813D3ED0AD70BE81624F108FD6168FE9456E9149159C6B770443966AE53A8F41` | `dist/DroidExtend-Setup-3.0.1.exe`（16:43:59） |
| `DroidExtend.apk` | 157,987 | `16E12E676EA69B33A4C7F63C28EC443A7B12A7C25B4A67071AE605382900D969` | `dist/DroidExtend.apk`（16:43:40；idsig `A4418C57…ABF8` 5,638 B 未上传） |
| `dx-app-3.0.1.exe` | 4,889,600 | `EC40D3884C479DD7F3DC08DDF73A2E4BCFA3C3AAE911F99E03DBD6CD4F72E19D` | `dist/dx-app-3.0.1.exe`（16:43:41） |
| `Stage11-AcceptanceReport-zh.md` | 88,636 | `C58E1851AB86E299F15DC6D8DB1243467F4AF35A09BEFA05A6320527DB6B8392` | `dist/Stage11-AcceptanceReport-zh.md`（17:38:05，发布时副本） |
| `Stage11-AcceptanceReport-en.md` | 110,527 | `DE561974002B8DC853C60140771D702603B29025EE6E7494EEC11D6AFCB830C0` | `dist/Stage11-AcceptanceReport-en.md`（17:48:10，发布时副本） |
| `Stage11-Evidence-and-Release.zip` | 21,217,298 | `2633D09EADBEE0325216FBB016F4E8E00E6B66BEA8F8CB71E7E5E89D993EB6DE` | `dist/Stage11-Evidence-and-Release.zip`（17:48:32） |

ZIP 为 17:48:31–32 由 `docs/evidence/stage11/scripts/build_stage11_archive.ps1` 生成的发布时快照：221 条目 = 217 载荷文件（23,810,329 B）+ SUMMARY/INDEX/INVENTORY + `MANIFEST.sha256`；验证员校验 220/220 条目与 MANIFEST 的 SHA-256/大小全部一致（`manifest_bad=0`）。ZIP 内包含 `EVIDENCE-INDEX.md`（36,022 B，`B1416C8C…4327`）、`INVENTORY.txt`（29,606 B，`DA0DEB69…1A78`）、`SUMMARY.md`（3,588 B，`CB8E051A…5A5F`）、本目录 `README.md` 的 17:40:21 发布前版本（5,178 B）及 `verifier-report.md` 的 17:34 定稿。

## 3 CI 事实（如实记录：发布 commit CI failure → 修复提交 CI success）

### 3.1 发布 commit 的 CI

- Rust CI run **`50472960871`**：https://github.com/Blank2007/DroidExtend/actions/runs/50472960871 （17:51:54–17:55:14 +08），head `0278e50`，**conclusion=failure**。
- 步骤结果：第 4 步 `fmt` success、第 5 步 `clippy` success；第 6 步 `cargo test --workspace --all-targets` **failure**；后续步骤 skipped。
- 唯一失败测试：`release::tests::set_version_same_version_does_not_bump_code_or_rewrite`（xtask bin 85 passed / 1 failed，断言输出 `changed: ["rust/dx-core/src/version.rs"]`）；其余所有测试套件均通过。
- **根因**：GitHub `windows-latest` checkout 为 CRLF 行尾；`rust/xtask/src/release.rs:589` 的 `rewrite_version_rs` 重建含 `current.is_prerelease()` 的行时只保留 `\n`、丢掉 `\r`，导致同版本 `set_version` 误报 `changed=[rust/dx-core/src/version.rs]`。仅测试/工具代码问题，不影响已发布的任何产物（本地 LF 工作树全绿）。

### 3.2 修复提交与新 CI

- 修复提交：`a7e9d90ce13618a73c3e8d96f2f50b808b5efb9d`（短 `a7e9d90`，2026-12-19 18:11:03 +08），标题「fix(xtask): preserve CRLF endings when rewriting version assertions」，1 文件 +27/−1：`rust/xtask/src/release.rs` 保留 LF/CRLF 行尾，并新增 CRLF fixture 回归测试 `set_version_same_version_is_a_noop_on_crlf_checkout`。
- 修复提交已推送；Rust CI run **`50474774336`**：https://github.com/Blank2007/DroidExtend/actions/runs/50474774336 （18:11:35–18:15:02 +08），**conclusion=success**。
- 修复后本地门禁：`fmt`=0、`clippy`=0、`cargo test --workspace --all-targets` 31 套件 **1368 passed / 0 failed / 0 ignored**（xtask 单元 87；发布前为 1367 passed，差 1 个新增 CRLF 回归测试）、`cargo xtask check` PASS 39 suites / 1368 passed、`verify-version` PASS（3.0.1，versionCode 77，24 literals）。

### 3.3 发布不可变

- tag `v3.0.1` 保持指向 `0278e50` 不变；`a7e9d90` 为纯测试/工具链修复，不改变产品源码、已发布产物与 `dist/` 发布快照，发布页 6 资产校验表不变。
- 发布后唯一代码提交为 `a7e9d90`；之后 docs 侧回填不产生新的产品变更。

## 4 与 17:48 发布快照的关系（发布后回填只改 docs）

- **发布快照（不可变）**：`dist/Stage11-AcceptanceReport-zh.md`、`dist/Stage11-AcceptanceReport-en.md`、`dist/Stage11-Evidence-and-Release.zip`，以及 ZIP 内的报告、`release/README.md`（17:40 发布前版本）、`EVIDENCE-INDEX.md`、`INVENTORY.txt`、`SUMMARY.md`、`verifier-report.md` 17:34 定稿（40,706 B，230 行，`8AEEAB04…399A`）。这些文件与发布页 6 资产校验表一致，发布后不再改写。
- **发布后仅改 docs**：`docs/阶段11-构建发版迁移与3.0.1.md`（头部、§1.1、DoD、§4.5、§5.1/§5.2、§6.2/§6.3、§7.1/§7.3、§9）、`docs/evidence/stage11/release/README.md`（追加「发布后回填」节）、新建本文件 `docs/evidence/stage11/release/release-record.md`；`docs/evidence/stage11/verifier-report.md` 的 §10.1 发布事实/CI 附录与 MINOR-5/6 状态更新由验证员于 18:20 追加。
- **结果**：docs 版本的中文报告、本目录 `README.md` 与 `verifier-report.md` 的字节/哈希已不同于 `dist/` 快照与 ZIP 内对应副本；这是「发布不可变 + 发布后只回填文档」的设计结果。6 个已发布资产、ZIP 与发布页校验表保持不变。发布快照仍包含发布前门禁 1367 passed 口径，1368 为 `a7e9d90` 修复后数字（新增 1 个 CRLF 回归测试）。
- 未修改：`dist/` 下所有发布文件、ZIP、英文报告（由 doc-en/lead 同步）、产品源码。

## 5 验证员独立核对（18:00–18:18，GitHub API 只读）

- release 页面、tag/commit、6 资产 size 与 SHA-256、`latest`、正文校验表与两次 CI run 由独立验证员 `stage5-verifier-3` 经 GitHub API 只读复核，记录于 `docs/evidence/stage11/verifier-report.md` §10.1（18:20；该文件 18:21:22 大小 51,634 B，`9596CF9F…`）。
- 验证员 17:34 定稿结论：PASS（本地可验证范围，带边界），BLOCKER 0 / MAJOR 0；MINOR-1/2/3/4 关闭；MINOR-5（发布前归档刷新）由 17:48 快照重建关闭；发布后新增 MINOR-6（CI-only xtask 工具测试 CRLF）已由 `a7e9d90` 修复。
- 仍开放：GAP-2（真实 UAC 安装/升级/卸载自动化回归）、GAP-5/UNVERIFIED-3（最终 Setup 与最终 exe 的独立副本重建）、UNVERIFIED-4 的 UAC 部分；UNVERIFIED-1（真实 GitHub 发布）已关闭。

## 6 开放项与后续

- F1/F2/F4/F5/F6 仍开放；真实 UAC 安装/升级/卸载需在隔离管理员环境验证；最终 Setup/exe 需在带 JDK/Android SDK/Inno Setup 的机器做独立副本重建核对哈希。
- 后续发版应保持 CI 在 CRLF checkout 上全绿（`a7e9d90` 已加回归测试）；发布快照与发布后文档回填的边界按本文件第 4 节维持。
