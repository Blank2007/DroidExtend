# Stage 11 Release Record — DroidExtend 3.0.1

状态：**发布前快照记录**（2026-12-19 17:36 更新；3.0.1 尚未发布）。本文件记录发布前冻结事实。发布后，release commit、tag、发布页 URL、6 资产 SHA-256 与 CI 结论回填到 `docs/阶段11-构建发版迁移与3.0.1.md` §5.2 与本目录 `release-record.md`；`dist/Stage11-*` 发布快照与 ZIP 不在发布后改写。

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

## 发布后回填字段（待 release-record.md 补录）

| 项 | 状态 |
|---|---|
| release commit SHA / 标题、annotated tag 对象、`v3.0.1` tag、`published_at` | 待发布后回填 |
| release id / URL / `prerelease=false` / `latest=v3.0.1` 复核 | 待发布后回填 |
| 6 资产在发布页的大小与 SHA-256（与上表核对） | 待发布后回填 |
| 发布 commit 的 GitHub Actions CI 结论 | 待发布后回填 |
| 报告 §5.2 回填记录（docs 版本，不改 dist 快照） | 待发布后回填 |
