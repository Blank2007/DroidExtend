# Stage 11 Release Record — DroidExtend 3.0.1

状态：**发布前冻结事实 + 发布后回填**（2026-12-19 18:25 更新；3.0.1 已于 17:52:04 +08 发布）。本文件上半部分「发布前冻结事实」为 17:36–17:40 冻结内容（随 17:48 发布快照进入 `dist/Stage11-Evidence-and-Release.zip`；ZIP 内副本为发布时版本，不再改写）；下半部分「发布后回填」为发布后补录的 release commit、tag、发布页 URL、6 资产、CI 事实与修复提交，详细记录见同目录 `release-record.md`。`dist/Stage11-*` 发布快照与 ZIP 不在发布后改写。

## 发布前冻结事实

- 目标版本：3.0.1（稳定小版本，非预发布，无 beta 三行警告）；versionCode 77；`cargo xtask verify-version` PASS（24 处版本字面量）；分支 `rust-rewrite`，计划 tag `v3.0.1`。
- 最终门禁（2026-12-19 16:45–16:46，`gates/exitcodes.txt` 5 项 exit=0）：fmt 0 B；clippy 216 B；cargo test 31 段 1,367 passed（95,241 B）；xtask check 39 suites 1,367 passed（99,476 B）；verify-version 65 B。
- 最终产物（`dist/`，16:44 `cargo xtask build all` 重建，`build/artifact-check.txt`）：

| 资产 | 字节 | mtime | SHA-256 |
|---|---|---|---|
| `DroidExtend-Setup-3.0.1.exe` | 28,167,575 | 16:43:59 | `813D3ED0AD70BE81624F108FD6168FE9456E9149159C6B770443966AE53A8F41` |
| `dx-app-3.0.1.exe` | 4,889,600 | 16:43:41 | `EC40D3884C479DD7F3DC08DDF73A2E4BCFA3C3AAE911F99E03DBD6CD4F72E19D` |
| `DroidExtend.apk` | 157,987 | 16:43:40 | `16E12E676EA69B33A4C7F63C28EC443A7B12A7C25B4A67071AE605382900D969` |
| `DroidExtend.apk.idsig` | 5,638 | 16:43:40 | `A4418C57619A9188489A77B1BCFE33ACDB887CD9169870B2DD2624804B9EABF8` |
| `notes-3.0.1.release.md` | 32,413 | 17:27:55 | `1F9ED244275080015EB7F08816F65E3DF7DF45750ED599AF9435EE07A173FD9E` |

- APK：`classes.dex` 与 3.0.0 字节一致；副本重建同 SHA-256（验证员副本证据）；验证员在副本重建 APK 上独立执行 `apksigner.bat verify --verbose`（v1/v2/v3 true、v3.1/v4 false、1 signer、exit 0），`aapt2 dump badging` versionCode 77 / versionName 3.0.1；最终 APK（16:43）未再副本重建。
- 独立验证：`docs/evidence/stage11/verifier-report.md`（17:34 最终定稿，40,706 B，230 行，SHA-256 `8AEEAB040F12AD0EC7F83458996B61EF3876C7798638F73852FB2EEB909E399A`）：PASS（本地可验证范围，带边界），BLOCKER 0 / MAJOR 0；MINOR-1/2/3/4、GAP-1/3/4、UNVERIFIED-2 关闭；MINOR-5（发布前归档刷新）由本快照重建关闭；GAP-2、GAP-5、UNVERIFIED-1/3/4 开放（发布后回填）。验证员 14:14 独立门禁跑在最终 `gui.rs`（`CF0C2152…`），16:45–16:46 门禁归档与真机/稳定性证据由验证员核对与独立复算；未独立重建最终 Setup 与最终 exe。
- 真机多轮完整回归：`docs/evidence/stage11/real-device/real-full/`（`summary.json`、`round-all-final.log`）：6 阶段 163/163 通过（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22），exe `EC40D388…E19D`；排查证据 `real-device/{real-device,real-mirror-fix,touch-probe,ui-probe}/` 与 `real-device/stability/`（16 文件，555,864 B）。
- 40 分钟 GUI 稳定性（无手机）：**PASS**。16:44:40 启动（16:44:41 窗口出现）、17:24:44 结束，实际 2403.8 s；最终 exe `EC40D388…E19D`；80/80 采样窗口存活（1.0）、80/80 可响应、`unresponsive=0`、`crash=0`；RSS 首 26.44 / 末 27.19 / 峰 27.38 / 均 26.97 MB（Δ +0.75 MB）；CPU 合计 20.42 s、均 0.86%；线程 15→10（峰 15）、句柄 354→349（峰 355）；交互 7/7（settings_open_close×2、move_window×2、minimize_restore×2、about_open_close）；截图 8/8 非空白；`WM_CLOSE` exit 0 / 0.2 s、无残留进程、无运行时错误日志行。证据：`docs/evidence/stage11/real-device/stability/`（16 文件，555,864 B）。
- 发布命令（仅 lead 执行）：`cargo xtask release 3.0.1 --notes dist/notes-3.0.1.release.md --asset dist/Stage11-AcceptanceReport-zh.md --asset dist/Stage11-AcceptanceReport-en.md --asset dist/Stage11-Evidence-and-Release.zip --branch rust-rewrite`（环境 `GIT_EXE`、`DX_UPLOAD_PROXY`、token 由 `GITHUB_TOKEN` 或 token 文件提供）。
- 验收报告（发布快照副本）：`dist/Stage11-AcceptanceReport-zh.md`、`dist/Stage11-AcceptanceReport-en.md` 与 `docs/阶段11-构建发版迁移与3.0.1.md`、`docs/STAGE11_NATIVE_TOOLCHAIN_AND_3_0_1.en.md` 内容一致；`dist/Stage11-Evidence-and-Release.zip` 由 `docs/evidence/stage11/scripts/build_stage11_archive.ps1` 生成（含 EVIDENCE-INDEX/INVENTORY/SUMMARY/MANIFEST）。
- 预期 6 资产：`DroidExtend-Setup-3.0.1.exe`、`DroidExtend.apk`、`dx-app-3.0.1.exe`、`Stage11-AcceptanceReport-zh.md`、`Stage11-AcceptanceReport-en.md`、`Stage11-Evidence-and-Release.zip`。

## 发布后回填（2026-12-19 18:16–18:25；只改 docs，不改 dist/ZIP）

发布事实由 lead 提供、独立验证员于 18:00–18:18 经 GitHub API 只读核对并写入 `verifier-report.md` §10.1（18:20）；本条与同目录 `release-record.md`、`docs/阶段11-构建发版迁移与3.0.1.md` §5.2 为 docs 侧回填。`dist/Stage11-AcceptanceReport-{zh,en}.md`、`dist/Stage11-Evidence-and-Release.zip` 与 ZIP 内 17:48:32 快照（含本 README 发布前版本、索引与 verifier 17:34 定稿）**保持不变**，因此 docs 版本的本文件与报告字节/哈希不同于 dist 与 ZIP 内副本。

| 项 | 发布后事实 |
|---|---|
| release commit | `0278e50e324c81adb9caa6612dc0354e50f68b56`（短 `0278e50`，2026-12-19 17:51:41 +08，标题「DroidExtend 3.0.1 — 阶段 11：工具链迁入 Rust、移除 Python 开发工具，并修复镜像分辨率与设置页状态同步」） |
| annotated tag | `v3.0.1` 对象 `7102ef1b0dce93b2fc1d57f7f132a9552b5ff6c0` → commit `0278e50e…`（发布后保持不变；本地 `refs/tags/v3.0.1` 对象为 `4468fc02…`，同 commit 仅标签元数据不同） |
| release id / URL | `488964569` / https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.1 |
| name / 状态 | `DroidExtend 3.0.1`；`draft=false`、`prerelease=false`；`published_at` `2026-12-19T09:52:04Z`（17:52:04 +08）；`latest=v3.0.1`（v2.4.9 保留但不再 latest） |
| target_commitish | `0278e50e324c81adb9caa6612dc0354e50f68b56` |
| release 正文 | `dist/notes-3.0.1.release.md`（32,413 B，134 行，`1F9ED244…FD9E`）+ 自动追加 `### 校验` 表（6 资产）；API 正文 27,069 字符、144 行，校验表与 6 资产 API digest 及本地一致 |
| 6 资产（API size/digest 与本地逐一一致） | Setup 28,167,575 B `813D3ED0AD70BE81624F108FD6168FE9456E9149159C6B770443966AE53A8F41`；APK 157,987 B `16E12E676EA69B33A4C7F63C28EC443A7B12A7C25B4A67071AE605382900D969`；dx-app 4,889,600 B `EC40D3884C479DD7F3DC08DDF73A2E4BCFA3C3AAE911F99E03DBD6CD4F72E19D`；zh 报告 88,636 B `C58E1851AB86E299F15DC6D8DB1243467F4AF35A09BEFA05A6320527DB6B8392`；en 报告 110,527 B `DE561974002B8DC853C60140771D702603B29025EE6E7494EEC11D6AFCB830C0`；ZIP 21,217,298 B `2633D09EADBEE0325216FBB016F4E8E00E6B66BEA8F8CB71E7E5E89D993EB6DE` |
| 发布 commit CI | Rust CI run `50472960871`（17:51:54–17:55:14）**failure**：fmt/clippy success，`cargo test --workspace --all-targets` 仅 `release::tests::set_version_same_version_does_not_bump_code_or_rewrite` 失败（xtask 85 passed/1 failed）；根因 GitHub `windows-latest` CRLF checkout，`rust/xtask/src/release.rs:589` 重建 `current.is_prerelease()` 行丢 `\r`；仅测试工具代码，不影响产物 |
| 修复提交 | `a7e9d90ce13618a73c3e8d96f2f50b808b5efb9d`（18:11:03，「fix(xtask): preserve CRLF endings when rewriting version assertions」，1 文件 +27/−1，新增 CRLF 回归测试）；CI run `50474774336`（18:11:35–18:15:02）**success**；修复后本地门禁 31 套件 1368 passed、`xtask check` 39 suites/1368、`verify-version` PASS（3.0.1/vc77/24 literals） |
| 报告回填位置 | `docs/阶段11-构建发版迁移与3.0.1.md` §5.2/§4.5/§6.3/§7.1/§7.3/§9；本目录 `release-record.md`；`verifier-report.md` §10.1 附录（18:20，验证员写入） |
