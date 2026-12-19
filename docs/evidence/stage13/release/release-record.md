# Stage 13 Release Record — DroidExtend v3.1.0

状态：**发布后回填定稿**（2026-12-20 03:20 +08）。本文件为 `docs/evidence/stage13/release/` 的发布记录，记录 v3.1.0 的发布身份、6 个资产、CI 事实、回填范围与发布快照的关系。发布事实由 lead 在发布后经 GitHub API 与本地 `git` 只读核对，并回填于 `docs/阶段13-UAC自提权去窗口与日志两档.md` §5.2、`docs/STAGE13_UAC_ELEVATION_WINDOWLESS_LOGS.en.md` §5.2、README/README.en、ADR-015、开发日志 §79.3 与 CHANGELOG §79.3。本文件与同目录 `github-*.json` 为**发布后新增**，不在发布时的 `dist/Stage13-Evidence-and-Release.zip` 内。

## 1 发布身份（GitHub API + 本地 git 核实）

| 项 | 值 |
|---|---|
| 版本 | 3.1.0（稳定正式版，非预发布，无 beta 三行警告；versionCode 79；`STAGE` 仍为历史值 7 / `gui-app-integration`） |
| release commit | `87b20ae147df08eae9f9a8ce6c0405c81bfdc921`（短 `87b20ae`，父提交 `a6d8b9debcda8f3fed44cbcc9d7428f6abf2fe12`） |
| commit 标题 | DroidExtend 3.1.0 — 阶段 13：启动一次 UAC 自提权、去 PowerShell/cmd 窗口与日志两档 |
| annotated tag | `v3.1.0`；GitHub API tag 对象 `72ae566923d5d7014a08d783cc6fcb816f5b3768`（message `DroidExtend 3.1.0`，tagger `Void_Blank`，2026-12-20 03:09:57 +08）→ `87b20ae`；本地 `git cat-file -p v3.1.0` 同为 tag → `87b20ae` |
| release id | `489368747` |
| release URL | https://github.com/Blank2007/DroidExtend/releases/tag/v3.1.0 |
| release name | `DroidExtend 3.1.0` |
| 状态 | `draft=false`、`prerelease=false` |
| published_at | `2026-12-19T19:10:16Z`（2026-12-20 03:10:16 +08） |
| latest | `v3.1.0`（`/releases/latest` 返回 v3.1.0 / id `489368747`；`v3.0.2`、`v3.0.1`、`v3.0.0`、`v2.4.9` 保留可回退，不再为 `latest`） |
| target_commitish | `87b20ae147df08eae9f9a8ce6c0405c81bfdc921` |
| 远端分支 | `rust-rewrite` = `87b20ae147df08eae9f9a8ce6c0405c81bfdc921` |
| 发布正文 | `dist/notes-3.1.0.release.md`（125 行，21,852 B，SHA-256 `3f9a8ad858775c60b119b93ce5468d674ab4628c0df31555876993dda5be7935`）+ 自动追加 `### 校验` 表（6 资产）；API 正文 18,481 字符，校验表各行大小/SHA-256 与 6 资产 API digest 及本地文件逐一一致 |

## 2 已发布资产（6 个；API size / sha256 与本地逐一一致）

| 资产 | 字节 | SHA-256 | 本地对应 |
|---|---|---|---|
| `DroidExtend-Setup-3.1.0.exe` | 28,168,109 | `4657defd17741122a18f9f7a17886013ac1088ac8a464f04a47298b508809b22` | `dist/DroidExtend-Setup-3.1.0.exe`（02:57:13 冻结，内嵌 02:56 README 快照；Inno 带时间戳不可字节复现，发布前已冻结，发布后未重建） |
| `DroidExtend.apk` | 157,987 | `628d1270a7879ebcc307d23cf60a7c24dafa96df4fc315b0a18f8246e8fb8326` | `dist/DroidExtend.apk`（versionCode 79 / 3.1.0；Android 侧无代码改动，仅版本号 bump） |
| `dx-app-3.1.0.exe` | 4,901,888 | `a3d1daaf39d98876c9d52a5a7ded5f784cc743b659742c94f4531640c316835a` | `dist/dx-app-3.1.0.exe`（`--version` = `DroidExtend 3.1.0 (stage 7: gui-app-integration)`） |
| `Stage13-AcceptanceReport-zh.md` | 36,469 | `6c2a9ad501e20b3e072d219119e159ecf063e7f2b6a208b9a7ff88cabd48af3b` | `dist/Stage13-AcceptanceReport-zh.md`（发布时快照；docs 工作树版本为发布后回填版） |
| `Stage13-AcceptanceReport-en.md` | 40,879 | `36a52b69946b6e0980f1c098469631bf6d21ee1db8916689fe6c1cc514f9f3fc` | `dist/Stage13-AcceptanceReport-en.md`（发布时快照；docs 工作树版本为发布后回填版） |
| `Stage13-Evidence-and-Release.zip` | 21,580,469 | `1712c9462fa01473005ecee804707992de23148afcfcbadbc1ad7116990af9a7` | `dist/Stage13-Evidence-and-Release.zip`（发布时快照） |

ZIP 由 `docs/evidence/stage13/scripts/build_stage13_archive.py` 生成（确定性：条目排序、1980-01-01 固定时间戳、`MANIFEST.sha256`）：178 条目 = 174 载荷文件（24,885,584 B）+ `EVIDENCE-INDEX.md` + `INVENTORY.txt` + `SUMMARY.md` + `MANIFEST.sha256`（177 项清单）。独立校验结果：178 entries / 177 manifest 项 / 0 bad / 0 unlisted。ZIP 内为发布前快照（含 `release/README.md`、`release/README.en.md`、`release/notes-3.1.0.release.md`、发布前报告 36,469 / 40,879 B、`verifier-report.md`、`EVIDENCE-INDEX.md`、`INVENTORY.txt`、`SUMMARY.md`），**发布后未改写**；本文件与 `github-*.json` 为发布后新增，不在 ZIP 内。

## 3 CI 事实

| 项 | 值 |
|---|---|
| workflow / run | `Rust CI` / [`50527994026`](https://github.com/Blank2007/DroidExtend/actions/runs/50527994026) |
| head | `87b20ae147df08eae9f9a8ce6c0405c81bfdc921`（发布提交） |
| 触发 | push 到 `rust-rewrite` |
| 时间 | 2026-12-19T19:10:08Z–19:14:19Z（2026-12-20 03:10:08–03:14:19 +08；job 运行 19:10:11Z–19:14:18Z） |
| 结论 | **success**（唯一 job `Rust baseline (fmt, clippy, test, xtask)` 全部步骤 success：Check formatting、clippy -D warnings、Build and run tests、Minimal dx-app binary smoke、xtask version/consistency/hash、xtask build/release dry-run plans、xtask check） |
| 说明 | 发布提交一次通过，无需 fix-forward；发布后 docs-only 回填提交不改产品/构建/CI path，不触发新一轮 Rust CI |

## 4 发布后回填与快照关系

- **docs 工作树已回填**（不重写发布快照）：阶段 13 中英文报告 §5.2 与顶部说明/§8 结论、`docs/evidence/stage13/release/release-record.md` 与 `github-*.json`（发布后新增）、README/README.en 阶段 13 段、ADR-015（中英，含索引行与状态）、开发日志 §79.3、CHANGELOG §79.3。
- **回填提交**：`190e415366294de2306b32b32b30f1a64d3f87a9`（`docs: 回填 3.1.0 发布事实、CI 结果与发布记录`，docs-only；push 后远端 `rust-rewrite` = `190e415`，因不触及 `rust.yml` paths 未触发新 CI，发布提交 `87b20ae` 的 run `50527994026` 仍为发布验证记录）；本文件由 follow-up docs 提交补记本行（`docs: 在阶段13发布记录中记录回填提交`，不改发布快照）。
- **保持发布时快照不改写**：`dist/Stage13-AcceptanceReport-{zh,en}.md`、`dist/Stage13-Evidence-and-Release.zip`、`dist/notes-3.1.0.release.md`（notes 即发布正文来源，21,852 B / `3f9a8ad8…`）；ZIP 内的 `release/README.md`、`release/README.en.md`、`release/notes-3.1.0.release.md`、`EVIDENCE-INDEX.md`、`INVENTORY.txt`、`SUMMARY.md`、报告与 verifier 报告均为发布前快照。
- **回滚**：3.0.2、3.0.1、3.0.0、2.4.9 的安装包、分支与 tag 保留；2.4.9 完整备份在 `D:\probe_test\backup-2.4.9`；`settings.json` 覆盖安装保留。
- **边界**：独立 verifier 为「带条件 PASS」（BLOCKER 0；MAJOR-1 已修、MINOR-1 接受并留 3.1.1、MINOR-2 误判已澄清）；40 分钟 GUI 稳定性按用户要求提前至 21 分钟结束（1260 s / 2400 s，43 采样、4 次交互正常、存活）；3.1.0 Setup 未重跑真实安装/覆盖升级/卸载；真实 UAC 由用户点「是」；`--no-elevate` 下驱动开关不可用；CLI 子命令仍以 UTC + `[INFO]` 写同一日志（MINOR-1）；应用内「检查更新/下载并安装」等 5 个入口仍为 `E_UNIMPLEMENTED`。详见 `verifier-report.md` 与两份报告 §6。

## 5 发布后新增证据文件（不在 ZIP 内）

| 文件 | 说明 |
|---|---|
| `release-record.md` | 本文件 |
| `github-release-api.json` | `GET /repos/Blank2007/DroidExtend/releases/489368747` 原始响应（发布后 03:11 +08 取得） |
| `github-ci-run-50527994026.json` | 发布提交 `Rust CI` run 查询响应（03:14 +08 取得，conclusion success） |
| `github-ci-jobs-50527994026.json` | 该 run 的 jobs/steps 响应（全部 success） |
