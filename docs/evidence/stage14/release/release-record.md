# Stage 14 Release Record — DroidExtend v3.2.0

状态：**发布后回填定稿**（2026-12-20 17:25 +08）。本文件为 `docs/evidence/stage14/release/` 的发布记录，记录 v3.2.0 的发布身份、6 个资产、CI 事实、发布后 3.0.9→3.2.0 补测、回填范围与发布快照的关系。发布事实由 lead 在发布后经 GitHub API、本地 `git` 与真机补测核对，并回填于 `docs/阶段14-补齐五个缺失功能：程序内更新测速光标检测与USB驱动.md` §5.2、`docs/STAGE14_IN_APP_UPDATE_LINKSPEED_CURSOR_USB_DRIVER.en.md` §5.2、README/README.en、ADR-016、开发日志 §80.3 与 CHANGELOG §80.3。本文件与同目录 `github-*.json`、`ci-job-156147007523.log` 及 `update-chain/3.2.0-attempts/` 为**发布后新增**，不在发布时的 `dist/Stage14-Evidence-and-Release.zip` 与 `MANIFEST.sha256` 内。

## 1 发布身份（GitHub API + 本地 git 核实）

| 项 | 值 |
|---|---|
| 版本 | 3.2.0（稳定正式版，非预发布，无 beta 三行警告；versionCode 80；`STAGE` 仍为历史值 7 / `gui-app-integration`） |
| release commit | `aad22673b65e4dd08a9b595ef412ebad3f10f2ac`（短 `aad2267`，父提交 `397ba60b206802d5818a4d581276b5ba040f23a8`，2026-12-20 16:56:55 +08） |
| commit 标题 | DroidExtend 3.2.0 — 阶段 14：程序内更新、数据线测速、光标绘制检测与 USB 驱动安装 |
| annotated tag | `v3.2.0`；tag 对象 `31f610ff445a11bb7d58530e86b05500f9d73bb3`（tagger `Void_Blank`，message `DroidExtend 3.2.0`，`1797757015 +0800` = 2026-12-20 16:56:55 +08）→ `aad2267`；本地 `git cat-file -p v3.2.0` 一致 |
| release id | `489853263` |
| release URL | https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.0 |
| release name | `DroidExtend 3.2.0` |
| 状态 | `draft=false`、`prerelease=false`（正文无 beta 警告三行） |
| created_at / published_at | `2026-12-20T08:57:08Z` / `2026-12-20T08:57:16Z`（16:57:08 / 16:57:16 +08） |
| latest | `v3.2.0`（`/releases/latest` 返回 v3.2.0 / id `489853263`；v3.1.0、v3.0.2、v3.0.1、v3.0.0、v2.4.9 保留可回退，不再为 `latest`） |
| target_commitish | `aad22673b65e4dd08a9b595ef412ebad3f10f2ac` |
| 远端分支 | `rust-rewrite` = `4819fd41d75457ada665fa07c1d3ccab733873cb`（发布提交 `aad2267` 之上的仅测试修复提交，见 §3） |
| 发布正文 | `dist/notes-3.2.0.release.md`（22,712 B，SHA-256 `2486b811e985566705424717cbf1839e7ec5cc852f07678881018ad255a60b6d`）+ 自动追加 `### 校验` 表（6 资产）；API 正文 18,641 字符；校验表各行大小/SHA-256 与 6 资产 API digest 及本地文件逐一一致 |

## 2 已发布资产（6 个；API size / sha256 与本地逐一一致，全部 `uploaded`）

| 资产 | 字节 | SHA-256 | 本地对应 |
|---|---|---|---|
| `DroidExtend-Setup-3.2.0.exe` | 28,322,162 | `74f1c6d5af2ca6cc2b61247bde5e62c840c4cb9a768a5d74256225c643655ff4` | `dist/DroidExtend-Setup-3.2.0.exe`（16:45:36 冻结，内嵌 16:41 定稿 README 快照；Inno 带时间戳不可字节复现，发布后未重建） |
| `DroidExtend.apk` | 157,987 | `37064405f83ad24059123363f6b09f6969de5fb9cd904ce514d164ec344fab96` | `dist/DroidExtend.apk`（versionCode 80 / 3.2.0；Android 侧仅版本号 bump） |
| `dx-app-3.2.0.exe` | 5,450,240 | `d8b829f3b6cc9d04b792749fe925ccccb63d947eca0037d23fcdaf0a13b002fb` | `dist/dx-app-3.2.0.exe`（15:32:25 重建，`--version` = `DroidExtend 3.2.0 (stage 7: gui-app-integration)`） |
| `Stage14-AcceptanceReport-zh.md` | 43,563 | `767b9cf5313b669a99964959ab6c45b6db4df8183d0a195d9a6f92a2d2f4a13f` | `dist/Stage14-AcceptanceReport-zh.md`（发布时快照；docs 工作树版本为发布后回填版） |
| `Stage14-AcceptanceReport-en.md` | 47,401 | `0003bd5bf07cd16d7902559d30b9714e06291b3bd1fb53f971b87dde98f0beb3` | `dist/Stage14-AcceptanceReport-en.md`（发布时快照；docs 工作树版本为发布后回填版） |
| `Stage14-Evidence-and-Release.zip` | 17,518,041 | `f20a23970ad2234f7ef19cfbfda957081ccf6d3da2aabdf011d518011a276a4d` | `dist/Stage14-Evidence-and-Release.zip`（发布时快照） |

ZIP 由 `docs/evidence/stage14/scripts/build_stage14_archive.py` 生成（确定性：条目排序、1980-01-01 固定时间戳、`MANIFEST.sha256`）：198 条目 = 194 载荷文件（21,079,692 B）+ `EVIDENCE-INDEX.md` + `INVENTORY.txt` + `SUMMARY.md` + `MANIFEST.sha256`（197 项清单）；校验 `testzip` 通过、0 缺失/多余/错误。ZIP 内为发布前快照（含 `release/README.md`、`release/README.en.md`、`release/notes-3.2.0.release.md`、发布前报告 43,563 / 47,401 B、`verifier-report.md` 46,556 B / `28decc61…`、`EVIDENCE-INDEX.md`、`INVENTORY.txt`、`SUMMARY.md`），**发布后未改写**。

## 3 CI 事实（含发布提交失败与 fix-forward）

| 项 | 值 |
|---|---|
| workflow | `Rust CI`（唯一 job `Rust baseline (fmt, clippy, test, xtask)`） |
| 发布提交 run | [`50604604707`](https://github.com/Blank2007/DroidExtend/actions/runs/50604604707)，head `aad2267`，2026-12-20T08:57:07Z–08:59:17Z（16:57:07–16:59:17 +08） |
| 发布提交结论 | **failure**：Check formatting、Lint (clippy, warnings are errors) 通过；`Build and run tests` 失败；后续步骤 skipped |
| 失败根因 | 唯一失败测试 `cli::tools::tests::cursor_report_smoke_writes_zip`（`rust/dx-app/src/cli/tools.rs` 测试模块）断言了开发机的固定系统光标位图文本（`arrow 32x32 hotspot 0,0 ...`），GitHub runner 的 15 个系统光标位图不同；其余 148 个 `dx-app` lib 测试与全部其它 job 步骤通过。属测试对机器环境敏感，非产品缺陷 |
| fix-forward 提交 | `4819fd41d75457ada665fa07c1d3ccab733873cb`（`test: 光标报告冒烟测试改为校验布局契约，适配 CI 系统光标差异`，2026-12-20 17:14 +08；仅 `#[cfg(test)]` 测试代码，1 file changed, 44 insertions(+), 20 deletions(-)）：从 `report.txt` 解析 `arrow`/`pen` 行与尺寸，按解析出的 `WxH` 校验 shapes 与 BMP 长度布局契约，不再依赖具体位图内容 |
| 修复后 run | [`50606353692`](https://github.com/Blank2007/DroidExtend/actions/runs/50606353692)，head `4819fd4`，2026-12-20T09:15:06Z–09:18:28Z（17:15:06–17:18:28 +08）→ **success**：job `156152432165` 11 步全部 success（Check formatting、clippy -D warnings、Build and run tests、Minimal dx-app binary smoke、xtask version/consistency/hash、xtask build/release dry-run plans、xtask check 全量 workspace 测试） |
| 对发布的影响 | tag `v3.2.0`、发布提交 `aad2267` 与 6 个资产均不变（修复仅测试代码）；发布后远端 `rust-rewrite` 位于 `4819fd4` |

## 4 发布后 3.0.9→3.2.0 真实更新链补测

3.2.0 发布后，在独立目录（`D:\probe_test\stage14\update-chain-320\app`，不触碰用户 `D:\DroidExtend`）用 3.0.9 测试构建（`dist/dx-app-3.0.9.exe`，5,450,240 B / `7f36b6db…`，当前 3.2.0 源码仅改版本号）实测程序内更新到 3.2.0，两次尝试：

| 尝试 | 时间（+08） | 过程 | 结果 |
|---|---|---|---|
| attempt 1 | 16:59:17–17:01:46 | 16:59:17 发现 v3.2.0 → 16:59:20 点击「下载并安装」→ 16:59:42 下载校验 → 16:59:45 出现 UAC（`consent.exe` 1 次）；UAC 未在时限内确认，17:01:46 `installer exit code 2`，探针超时结束 | 无 result.json；`apply_update.log` 记录 `installer exit code 2` |
| attempt 2 | 17:04:04–17:08:03 | 17:04:04 发现 v3.2.0 → 17:04:07 点击 → 17:04:09 开始下载 → 17:05:20 下载完成并校验 `sha256 74f1c6d5…` → 17:05:22 写 `apply_update.ps1`、launcher exit 0 → 17:05:23 启动 Setup 并弹出 UAC（`consent.exe` 1 次）→ UAC 未在 2 分钟内确认 → 17:07:24 `installer exit code 2` → 脚本重启原 3.0.9 → 17:08:03 结果 23/28 | 失败项：`apply_log_installer_exit_code_0`、`installed_exe_matches_320`、`installed_exe_version_320`、`new_app_log_320`、`new_app_auto_check_latest`；`app\DroidExtend.exe` 仍 5,450,240 B / `7f36b6db…`，`--version` = 3.0.9，`updates\` 只剩 `apply_update.log`，`settings.json` 保留，优雅退出 0.6–1.4 s exit 0 |

结论：3.0.9→3.2.0 的**发现新版、弹窗、下载 28,322,162 B、SHA-256 校验、`apply_update.ps1` 交接、Setup 启动与 UAC 弹窗**均在真机实测通过；两次尝试的 UAC 均未在时限内被确认，**3.2.0 Setup 自身的静默安装/覆盖升级未在真机完成**。完整静默安装 → 重启 → 自动检查链由 3.0.9→3.1.0 的 27/28 覆盖（`update-chain/`）；3.2.0 Setup 与 3.1.0 共用同一 Inno 脚本（仅 AppVer 与内嵌 README 变化）。用户当前 `D:\DroidExtend` 仍为 3.0.2，从 3.0.2 手动安装 3.2.0 时将是 3.2.0 Setup 的首次真机安装。

## 5 发布后回填与快照关系

- **docs 工作树已回填**（不重写发布快照）：阶段 14 中英文报告 §5.2 与顶部说明、§1.2/§4.4/§4.6/§6/§7/§8；`docs/evidence/stage14/release/`（本文件、`github-*.json`、`ci-job-156147007523.log`）与 `docs/evidence/stage14/update-chain/3.2.0-attempts/`；README/README.en 阶段 14 段与已知限制；ADR-016（中英，含索引行、状态与发布事实）；开发日志 §80.3、CHANGELOG §80.3。
- **回填提交**：`487116fda25f7d76ef245f80285677e5e75185df`（`docs: 回填 3.2.0 发布事实、CI 结果与发布记录`，2026-12-20 17:39 +08，22 files changed, 2364 insertions(+), 59 deletions(-)，已推送 `rust-rewrite`；包含中英文报告、README/README.en、ADR-016、开发日志/CHANGELOG §80.3、本文件与 `github-*.json`、`3.2.0-attempts/`）。该提交后另有 follow-up docs 提交仅把本回填提交哈希写入本文件；docs-only 提交不触及 `rust.yml` paths，不触发新 CI（CI 验证记录为发布提交 run `50604604707` 与 fix-forward run `50606353692`）。
- **发布后 HEAD 顺序**：`aad2267`（发布提交）→ `4819fd4`（CI 测试修复）→ `487116f`（发布事实回填）→ follow-up docs 提交（记录回填提交哈希）。
- **保持发布时快照不改写**：`dist/Stage14-AcceptanceReport-{zh,en}.md`、`dist/Stage14-Evidence-and-Release.zip`、`dist/notes-3.2.0.release.md`；`docs/evidence/stage14/release/README.md`、`release/README.en.md`、`release/notes-3.2.0.release.md`、`EVIDENCE-INDEX.md`、`INVENTORY.txt`、`SUMMARY.md`、`verifier-report.md` 保持发布前内容（新增文件不在 ZIP/MANIFEST 内）。
- **回滚**：3.1.0、3.0.2、3.0.1、3.0.0、2.4.9 的安装包、分支与 tag 保留；2.4.9 完整备份在 `D:\probe_test\backup-2.4.9`；`settings.json` 覆盖安装保留。
- **边界**：独立 verifier 为「带条件 PASS」（发布前快照；BLOCKER 0；ENV-1 环境限制、MINOR-1 linkspeed 日志级别、MINOR-2 证据边界）；40 分钟 GUI 稳定性未重跑（按用户要求缩短测试，沿用阶段 13 的 21 分钟记录）；3.2.0 安装器自身的静默安装未在真机完成（见 §4）；用户 3.0.2 安装版需手动安装一次 3.2.0。

## 6 发布后新增证据文件（不在 ZIP/MANIFEST 内）

| 文件 | 说明 |
|---|---|
| `release/release-record.md` | 本文件 |
| `release/github-release-api.json` | `GET /repos/Blank2007/DroidExtend/releases/tags/v3.2.0` 原始响应（17:19 +08 取得） |
| `release/github-latest-api.json` | `GET /repos/Blank2007/DroidExtend/releases/latest` 响应（`latest` = v3.2.0 / id `489853263`） |
| `release/github-runs-api.json` | 最近 `Rust CI` runs 列表响应 |
| `release/github-ci-jobs-50604604707.json` | 发布提交 run 的 jobs/steps 响应（failure） |
| `release/github-ci-jobs-50606353692.json` | fix-forward run 的 jobs/steps 响应（success，11 步全过） |
| `release/ci-job-156147007523.log` | 发布提交 run 的失败 job 日志（定位唯一失败测试 `cursor_report_smoke_writes_zip`） |
| `release/github-*.json` 与 `release/ci-job-156147007523.log` 等 | 发布后 API 快照与失败 job 日志（17:19 +08 取得），已随回填提交 `487116f` 入库 |
| `update-chain/3.2.0-attempts/update_chain_probe_320.py` | 3.0.9→3.2.0 补测脚本 |
| `update-chain/3.2.0-attempts/attempt-1/` | attempt 1：`probe.log`、截图、`apply_update.log`、settings |
| `update-chain/3.2.0-attempts/attempt-2/` | attempt 2：`probe.log`、`run/result.json`、截图、`apply_update.log`、`DroidExtend.log`、settings |
