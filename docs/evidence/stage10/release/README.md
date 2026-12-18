# Stage 10 release evidence — v3.0.0 release record (post-release backfill)

本目录归档 `v3.0.0` 正式发布的事实与发布前盘面核对值。**`v3.0.0` 已于 2026-12-19 07:48:42（+08）由 `tools/release.py` 完成发布**；本文件于 07:56 回填发布记录（docs 版本）。**已发布的 `dist/Stage10-AcceptanceReport-zh.md`、`dist/Stage10-AcceptanceReport-en.md` 与 `dist/Stage10-Evidence-and-Release.zip` 是发布时副本，不得改写；docs 版本报告（`docs/阶段10-3.0.0正式版与Python移除.md`）与本文件为发布后回填终版（哈希因回填而变化，属预期）。** 按 lead 指示，发布后回填不重建 `EVIDENCE-INDEX.md` 与 ZIP；索引记录的是发布时归档快照（本文件与 docs 报告在回填后的哈希变化不在旧索引内）。

## 1. 发布事实（2026-12-19 07:48:42 +08；GitHub API 实测 07:49–07:52）

| 项 | 值 |
| --- | --- |
| Release | https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0 （id `488608897`，标题 `DroidExtend 3.0.0`，`prerelease=false`、`draft=false`，`published_at` 2026-12-18T23:48:17Z = 2026-12-19 07:48:17 +08） |
| latest | `v3.0.0`（GitHub `/releases/latest` 实测，`prerelease=false`）；旧 `v2.4.9` 保留留档但**不再是 latest** |
| 发布 commit | `68d2fa0091d90679fc5ad2219fe6647dec982390`（短 `68d2fa0`），标题“DroidExtend 3.0.0 — 阶段 10 正式版：默认 Rust GUI、移除 Python 运行时”，commit date 2026-12-18T23:48:06Z |
| Tag | `v3.0.0`（annotated tag 对象 `0cb4aa4bceb672f770c5a8b590fe07188cc61fba` → commit `68d2fa0`，tagger date 2026-12-18T23:48:12Z） |
| 发布执行 | `tools/release.py` 于 07:48:42 完成 tag、Release 创建与 6 资产上传；发布后 docs 回填不产生新 CI run（`rust.yml` paths 不含 README/docs/日志） |
| Release 说明 | `dist/notes-3.0.0.release.md` 18,995 B / 107 行 / 07:41:36 / SHA-256 `a0b6ed7377f7967c7ed1101a1a12affb2bdfb1ffa629d49e098bbae072570cc1`；release body 末尾由 `release.py` 自动追加 6 资产中文“### 校验”表（大小 + SHA-256 小写，已核对与 API digest 一致） |

### 1.1 发布资产（6 项，GitHub API size 与 sha256 digest 与本地逐一一致）

| 资产 | 大小（B） | SHA-256 |
| --- | ---: | --- |
| `DroidExtend-Setup-3.0.0.exe` | 28,161,677 | `E659456FA46AEDCFD649254C9F85F7B88AAE2AEA03E53C4F3B12A14712EA8C5F` |
| `DroidExtend.apk` | 162,083 | `40AE4E42FB5C86485BF5B3EFD3705542FB9A148D32227145E096800F8938FC1D` |
| `dx-app-3.0.0.exe` | 4,880,896 | `C384A02360055BB53185F2006E58BE9F91FE3C71FC7A5A59C652C92CA322DB77` |
| `Stage10-AcceptanceReport-zh.md` | 77,081 | `BE56753D25E119B226EC4E2B64B7F5AF6525710C5164832423607722C1608010` |
| `Stage10-AcceptanceReport-en.md` | 77,542 | `C258C76351630A9AFA79CBA13AFBF45A0467077C8B86472FB7CF2D6AAD052E92` |
| `Stage10-Evidence-and-Release.zip` | 2,694,235 | `BC26A2055534E44304FB554BA637131FCF2780E1DE71EAA83B7F8E46F5B4A138` |

### 1.2 CI 运行结果（Rust CI run `50413151114`）

- URL：https://github.com/Blank2007/DroidExtend/actions/runs/50413151114 ；`head_sha` = `68d2fa0091d90679fc5ad2219fe6647dec982390`；event `push`；display_title 同发布 commit。
- 最终状态：**completed / failure**（`updated_at` 2026-12-18T23:51:25Z = 2026-12-19 07:51:25 +08；07:51:34 轮询确认）。
- 唯一 job `Rust baseline (fmt, clippy, test, xtask)`（runner `windows-2025-vs2026`）：Set up job / checkout / Install pinned Rust toolchain / `Check formatting` / `Lint (clippy)` 均 success；**`Build and run tests` failure**——`dx-app --test stage7_cli` 20 passed / 3 failed：
  - `doc_bodies_report_the_running_version_and_date`（`dx-app/tests/stage7_cli.rs:1001`）：断言中文 manual 首行含“使用说明”，runner 输出英文 `DroidExtend manual v3.0.0`；
  - `doc_and_privacy_serve_embedded_assets`（`stage7_cli.rs:966`）：中英文隐私正文相同，`assert_ne!` 失败；
  - `stop_when_idle_is_a_noop_and_quit_flag`（`stage7_cli.rs:1261`）：缺少中文日志“当前没有在投屏”。
- 后续步骤 skipped：Minimal dx-app binary smoke、xtask version/consistency/hash、Stage 9 packaging static tests (Python)、xtask build/release dry-run plans、xtask check。
- 其余已执行 target 均通过；症状与 runner 默认界面语言/环境相关（本地中文环境门禁 1265 passed / 0 failed，verifier 独立复跑一致）。**该 CI 失败不改变 3.0.0 产物与发布资产**；未修复/未重跑，已列入验收报告 §8.3 / §9 F8 后续跟进。

## 2. 发布前已知事实（2026-12-19 07:29–07:33 核对，保留存档）

| 项 | 值 |
| --- | --- |
| 分支 / 发布前基线 | `rust-rewrite` / `26d8cf6`（`Merge stage10-release`）；功能提交 `d35fb54`；3.0.0 bump 与文档/证据在发布前工作树未提交（已随发布 commit `68d2fa0` 提交） |
| 版本 | `3.0.0`（`host/version.py`、`rust/Cargo.toml`、`AndroidManifest.xml` `versionCode 76` / `versionName 3.0.0`、`dx-core` version、`DroidExtend.iss` `AppVer`）；`cargo xtask verify-version` = `PASS (3.0.0, versionCode 76, 25 literals checked)` |
| `dist/dx-app-3.0.0.exe` | 4,880,896 B，SHA-256 `c384a02360055bb53185f2006e58be9f91fe3c71fc7a5a59c652c92ca322db77`，`--version` = `DroidExtend 3.0.0 (stage 7: gui-app-integration)` |
| `dist/DroidExtend-Setup-3.0.0.exe` | 28,161,677 B，SHA-256 `e659456fa46aedcfd649254c9f85f7b88aae2aea03e53c4f3b12a14712ea8c5f`，mtime 07:13:43（MAJOR-1 修复后重建） |
| `dist/DroidExtend.apk` | 162,083 B，SHA-256 `40ae4e42fb5c86485bf5b3efd3705542fb9a148d32227145e096800f8938fc1d`（versionCode 76 / 3.0.0） |
| `dist/notes-3.0.0.release.md` | 18,995 B，107 行，mtime 07:41:36，SHA-256 `a0b6ed7377f7967c7ed1101a1a12affb2bdfb1ffa629d49e098bbae072570cc1` |
| 验收报告副本（发布时） | `dist/Stage10-AcceptanceReport-zh.md` 77,081 B `BE56753D…8010`、`dist/Stage10-AcceptanceReport-en.md` 77,542 B `C258C763…52E92` |
| 证据归档（发布时） | `docs/evidence/stage10/`（95 文件 / 2,838,776 B；`EVIDENCE-INDEX.md` 25,161 B `F0FA2F5F…43A4`）；`dist/Stage10-Evidence-and-Release.zip` 2,694,235 B / 117 条目 / `BC26A205…A138`（MANIFEST 116/116 校验通过） |
| 第三方组件许可 | `第三方组件许可.txt` 8 节 / 249 行 / 14,074 B |
| 验证结论 | 独立 verifier：PASS（限定边界），无未关闭 BLOCKER/MAJOR；MAJOR-1 关闭；MINOR-1 开放（已知限制）；UNVERIFIED-1/2/3 见验收报告 §6 |

## 3. 回填说明与后续

1. 发布后回填仅修改 docs 版本文件：`docs/阶段10-3.0.0正式版与Python移除.md`（发布后回填终版 83,522 B / 517 行 / SHA-256 `B3832D3E02CE9F59D5C05FF31FC59AE891F547FD8002FF1A06211F59183B14B2`，0 占位符）与本文件；**未改写** 已发布的 `dist` 报告副本、ZIP、`docs/evidence/stage10/` 其他归档文件，**未重建** `EVIDENCE-INDEX.md` 与 ZIP。
2. 英文报告 `docs/STAGE10_3_0_0_RELEASE.en.md` 的发布事实对应回填由英文报告维护者处理；已发布的 `dist/Stage10-AcceptanceReport-en.md` 保留发布时副本（77,542 B `C258C763…52E92`）。
3. 发布记录明细另见同目录 `release-record.md`（英文报告维护者 07:54 归档，包含发布 API 响应与 CI 明细）；本 README 为其摘要与中文口径，两者内容以 GitHub API 实测为准。
4. `EVIDENCE-INDEX.md` 为发布时归档快照（包含发布时 `release/README.md` 与 `release/` 占位说明的哈希）；如需发布后完整索引，可在后续按新文件名另出，不覆盖已上传 ZIP。
5. 后续跟进：CI run `50413151114` 的 3 个 `stage7_cli` 测试失败（F8）、MINOR-1（`sync_autostart` 全局副作用）、UNVERIFIED-1/2/3 与 GUI 5 个未实现 act（验收报告 §6、§9）。
