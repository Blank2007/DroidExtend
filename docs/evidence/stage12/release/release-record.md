# Stage 12 Release Record — DroidExtend v3.0.2

状态：**发布后回填定稿**（2026-12-19 22:00 +08）。本文件为 `docs/evidence/stage12/release/` 的发布记录，记录 v3.0.2 的发布身份、6 个资产、CI 事实、回填范围与发布快照的关系。发布事实由 lead 在发布后经 GitHub API 与本地 `git` 只读核对，并回填于 `docs/阶段12-修复2.4.9应用内更新失败与3.0.2.md` §5.2、`docs/STAGE12_FIX_2_4_9_IN_APP_UPDATE_AND_3_0_2.en.md` §5.2、`docs/evidence/stage12/verifier-report.md` §8、README/README.en、ADR-014、开发日志 §78.3 与 CHANGELOG §78.3。

## 1 发布身份（GitHub API + 本地 git 核实）

| 项 | 值 |
|---|---|
| 版本 | 3.0.2（稳定 hotfix，非预发布，无 beta 三行警告） |
| release commit | `de34e9aa68930fbea0579246f1c811a9a52967fa`（短 `de34e9a`，父提交 `893f2e9c797b34887306ff91f9be4e9c63364cf0`） |
| commit 标题 | DroidExtend 3.0.2 — 阶段 12 hotfix：修复 2.4.9 应用内更新失败（`/DIR=D:\`） |
| annotated tag | `v3.0.2`；本地 tag 对象 `dfa4e8a5ffbc5e66da0c88de5a6867dbf8f4e4fe` → `de34e9a`；GitHub API tag 对象 `5df2c3c187d1cf80152fecc9fda2d613c25bbdf9`（message `DroidExtend 3.0.2`，tagger `Void_Blank`，2026-12-19T13:52:28Z）→ `de34e9a` |
| release id | `489128311` |
| release URL | https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.2 |
| release name | `DroidExtend 3.0.2` |
| 状态 | `draft=false`、`prerelease=false` |
| published_at | `2026-12-19T13:52:35Z`（2026-12-19 21:52:35 +08） |
| latest | `v3.0.2`（`/releases/latest` 返回 v3.0.2 / id `489128311`；`v2.4.9`、`v3.0.0`、`v3.0.1` 保留可回退，不再为 `latest`） |
| target_commitish | `de34e9aa68930fbea0579246f1c811a9a52967fa` |
| 远端分支 | `rust-rewrite` = `de34e9aa68930fbea0579246f1c811a9a52967fa` |
| 发布正文 | `dist/notes-3.0.2.release.md`（121 行，24,957 B，SHA-256 `823badd2abfb830bff02ca203bd40509f79860f9bcb45ced7f2419d241197a6b`）+ 自动追加 `### 校验` 表（6 资产）；API 正文 21,275 字符，校验表各行大小/SHA-256 与 6 资产 API digest 及本地文件逐一一致 |

## 2 已发布资产（6 个；API size / sha256 与本地逐一一致）

| 资产 | 字节 | SHA-256 | 本地对应 |
|---|---|---|---|
| `DroidExtend-Setup-3.0.2.exe` | 28,164,666 | `6e5b974fd0c3ce98cac620ec41a9433dba7d354a8c3b522a34e7c98c1cc14943` | `dist/DroidExtend-Setup-3.0.2.exe`（20:37:17 冻结；Inno 带时间戳不可字节复现） |
| `DroidExtend.apk` | 157,987 | `e7f0adda7ca33091568348f3150f5f0c6c353fe2c77c05ed5c65b20713c461f3` | `dist/DroidExtend.apk`（versionCode 78 / 3.0.2；clean copy 重建同 SHA） |
| `dx-app-3.0.2.exe` | 4,889,600 | `1e177f74e205aff89d8c79dd6fa97f04a1d4012f18419542f91f182a11e804a7` | `dist/dx-app-3.0.2.exe`（`--version` = `DroidExtend 3.0.2 (stage 7: gui-app-integration)`） |
| `Stage12-AcceptanceReport-zh.md` | 34,050 | `d15c968801dce92fca1c097a865e5d2d21b80ab31999fe23096213ac56cb77ea` | `dist/Stage12-AcceptanceReport-zh.md`（发布时快照；docs 工作树版本为发布后回填版） |
| `Stage12-AcceptanceReport-en.md` | 35,858 | `7a1779d53f52597564b4c68cb57120eb5af768c44bff640941866a2fba8c1415` | `dist/Stage12-AcceptanceReport-en.md`（发布时快照；docs 工作树版本为发布后回填版） |
| `Stage12-Evidence-and-Release.zip` | 1,309,913 | `5b1d4686cfd5b7146055d97a475798f959ecedf21d7ea27126c2f19c3fb5266b` | `dist/Stage12-Evidence-and-Release.zip`（发布时快照） |

ZIP 由 `docs/evidence/stage12/scripts/build_stage12_archive.ps1` 生成（确定性：条目排序、1980-01-01 固定时间戳、`MANIFEST.sha256`）：94 条目 = 90 载荷文件（3,178,059 B）+ `EVIDENCE-INDEX.md` + `INVENTORY.txt` + `SUMMARY.md` + `MANIFEST.sha256`（93 项清单）。独立校验结果：94 entries / 93 manifest 项 / 0 bad / 0 unlisted。ZIP 内为发布前快照（含 `release/README.md` 4,188 B、`verifier-report.md` 14,919 B、发布前报告 34,050 / 35,858 B、notes 24,957 B），**发布后未改写**；本文件为发布后新增，不在 ZIP 内。

## 3 CI 事实

| 项 | 值 |
|---|---|
| workflow / run | `Rust CI` / [`50495409668`](https://github.com/Blank2007/DroidExtend/actions/runs/50495409668) |
| head | `de34e9aa68930fbea0579246f1c811a9a52967fa`（发布提交） |
| 触发 | push 到 `rust-rewrite` |
| 时间 | 2026-12-19T13:52:27Z–13:56:26Z（21:52:27–21:56:26 +08） |
| 结论 | **success** |
| 说明 | 发布提交一次通过，无需 fix-forward；发布后 docs-only 回填提交不改产品/构建/CI path，不触发新一轮 Rust CI |

## 4 发布后回填与快照关系

- **docs 工作树已回填**（不重写发布快照）：阶段 12 中英文报告 §5.2、`docs/evidence/stage12/verifier-report.md` §8 与 GAP-1/基线、`docs/evidence/stage12/release/README.md` §3 与 ZIP 行、README/README.en 阶段 12 段、ADR-014（中英）、开发日志 §78.3、CHANGELOG §78.3、本节。
- **回填提交**：`b8eaf0056fa1fea5b4637c21a2ee10fd3fc9f298`（docs-only；push 后远端 `rust-rewrite` = `b8eaf00`，因不触及 `rust.yml` paths 未触发新 CI，发布提交 `de34e9a` 的 run `50495409668` 仍为发布验证记录）。
- **保持发布时快照不改写**：`dist/Stage12-AcceptanceReport-{zh,en}.md`、`dist/Stage12-Evidence-and-Release.zip`、`dist/notes-3.0.2.release.md`（notes 即发布正文来源，24,957 B / `823badd2…`）；ZIP 内的 `release/README.md`、`verifier-report.md`（14,919 B / `26934d5c…`）、`EVIDENCE-INDEX.md`、`INVENTORY.txt`、`SUMMARY.md` 均为发布前快照。
- **回滚**：3.0.1、3.0.0、2.4.9 的安装包、分支与 tag 保留；2.4.9 完整备份在 `D:\probe_test\backup-2.4.9`。
- **边界**：发布后无第三方独立验证（独立验证代理因上游 429 未运行）；真实 UAC 由用户点击；真实卸载/全新安装/2.4.9 GUI 下载环节未逐项演练（见 `verifier-report.md` §6）。
