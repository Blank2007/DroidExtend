# 阶段 11 独立验证报告（DroidExtend 3.0.1：xtask 原生构建/发布工具链、Python 工具移除、MINOR-1 修复与真机回归）

- 验证员：stage5-verifier-3（独立验证，task-58）
- 初稿：2026-12-19 13:30；中间定稿：14:18；**最终定稿：2026-12-19 17:34；发布后附录定稿：18:20（Asia/Shanghai）**
- 被验证仓库：主树 `D:\dsh projects\droid-extend`（分支 `rust-rewrite`，发布 commit `0278e50e324c81adb9caa6612dc0354e50f68b56`（17:51:41），tag `v3.0.1`→0278e50；发布前以 `9b92e4f` + 阶段 11 未提交工作树为对象，17:48 封包后全部入 commit；发布后修复提交 `a7e9d90`（仅测试工具 CRLF 修复，不改产品产物））
- 独立副本：`D:\probe_test\stage11-verify\repo`（不含 `dist`，由副本自行构建产物）；日志与临时产物在 `D:\probe_test\stage11-verify\**`
- 写作用域：本文件 + `D:\probe_test\stage11-verify\**`；未改产品源码/脚本/配置，未 git commit，未触碰手机/真实 VDD/注册表；17:52 发布后仅以 GitHub API 只读核对 release 正文/资产/CI 运行（修复提交 a7e9d90 由 lead 完成）（真机多轮与 40 分钟 GUI 稳定性由 lead 在 Windows 真窗/真机执行，本报告独立复算并核对落盘 JSON/日志/截图与哈希）

## 验证边界（必读）

1. **验证员独立复跑的门禁**在 14:14 于主树 `rust/` 执行（当时 `gui.rs` 已是最终 `CF0C2152…`）：fmt/clippy/test 全部 exit 0、31 段 1367 passed。此后 16:09 `rust/dx-shell/web/app.js` 再修复（+31/−18，`9BA5DA26…`），16:44 重建全部产物，**lead 于 16:45–16:46 复跑全门禁**（`fmt`/`clippy`/`cargo test`/`xtask check`/`verify-version` 均 exit 0，31 段 1367 passed，39 suites，24 literals；日志已归档 `docs/evidence/stage11/gates/`，9 文件 212,489 B）。本报告**逐项核对了 16:45–16:46 归档日志内容、exitcodes 与结论**，并审阅了 16:09 `app.js` 的 diff；未在 16:09 改动后由验证员再次独立重跑 cargo 门禁（标注于 UNVERIFIED-3 的边界说明）。
2. **发布前边界与发布后核对**：17:34 定稿时 HEAD 仍为 `9b92e4f`、无 `v3.0.1` tag、未发布，因此当时把真实 release/tag/资产/latest/正文校验表/CI 列为 UNVERIFIED-1、不把本机结果写成发布成功；**17:52:04 发布后**，验证员经 GitHub API 只读核对了 release 488964569、tag `v3.0.1`、6 资产 size/SHA256、latest、正文校验表与 CI（发布 commit run 50472960871 failure → 修复 `a7e9d90` run 50474774336 success），结果见 §10.1，UNVERIFIED-1 关闭；发布后附录写入 docs 报告，不修改已发布 ZIP/校验表。
3. **最终身份（16:44 重建，17:30 复核）**：`dist/dx-app-3.0.1.exe` `EC40D388…E19D`（4,889,600 B，16:43:41）= `rust/target/release/dx-app.exe`（16:15:22 重建，同哈希）= 真机 `real-full` 与 40 分钟稳定性使用的 `D:\probe_test\stage11-e2e\stage\DroidExtend.exe`（同一文件）；`dist/DroidExtend-Setup-3.0.1.exe` `813D3ED0…8F41`（28,167,575 B，16:43:59）；`dist/DroidExtend.apk` `16E12E67…D969`（157,987 B，16:43:40；与 3.0.0 `classes.dex` 字节一致）。17:48 发布前最后刷新后：docs/dist 中英文报告（CN 88,636 B `C58E1851…`、EN 110,527 B `DE561974…`）、`SUMMARY.md`/`EVIDENCE-INDEX.md`/`INVENTORY.txt` 与 ZIP（21,217,298 B `2633D09E…B6DE`）已同步并通过验证员全量校验（MINOR-5 关闭，见 §10.1）。
4. **真机证据由 lead 执行，验证员独立复算**：`real-full` 6 阶段 163/163（exe `EC40D388…`）与 40 分钟稳定性 PASS（16:44:40–17:24:44，2403.8 s，exe `EC40D388…`）已复制到 `docs/evidence/stage11/real-device/`；验证员逐文件 SHA256 比对复制件与 probe 源一致（real-device 128/130 静态文件一致，另 2 个 live 稳定性文件在 lead 最终复制后 16/16 一致；real-full summary 独立复算 163/163）。真实 UAC 安装/升级/卸载未执行（GAP-2/UNVERIFIED-4）；最终版 exe/Setup 未在副本独立重建（GAP-5/UNVERIFIED-3）。
5. **不可将本报告的 dry-run、副本 APK 字节复现、合成探针或 GUI 稳定性写成“完整真机回归”**：真机回归为 lead 执行、本报告仅复核证据；合成/本机结果均单独标注范围。

## 1. 仓库身份与最终产物

- 发布前 HEAD `9b92e4f`（`fix(ci): pin GUI test language and allow DX_SYSTEM_LANG override`），分支 `rust-rewrite`；阶段 11 改动当时为未提交工作树（16:44 实测 43 文件变更，+1,466/−3,687：13 删除 + 30 修改），17:51:41 提交为 `0278e50e…` 并打 tag `v3.0.1`；发布后修复提交 `a7e9d90`（xtask CRLF 测试工具修复，不改产品）。
- 版本来源 `rust/Cargo.toml` `[workspace.package] version = "3.0.1"`；`cargo xtask verify-version`：`version check: PASS (3.0.1, versionCode 77, 24 literals checked)`。
- 最终源码关键哈希（17:30 实测）：`rust/xtask/src/build.rs` 74,690 B `302B9E47…`；`release.rs` 111,960 B `75BC8263…`；`autorel.rs` 58,262 B `4A0DB179…`；`rust/dx-app/src/cli/gui.rs` 137,104 B `CF0C21525E5F491A0C8DD1241B25364C9B8E909395415A7341720C2347027F40`（13:56:43，diff +824/−62）；`rust/dx-shell/web/app.js` 53,184 B `9BA5DA26DCB3D294CBBEA78302A8B028DD076B11EEF557429ACDC0E0796BC9E3`（16:09:34，diff +31/−18，pump Promise/`pumpAgain` 修复设置页复选框回写旧值与 mirror 完整分辨率）。

### 1.1 最终 3.0.1 产物（主树 dist/，17:30 实测）

| 产物 | 大小 (B) | mtime | SHA256 |
|---|---|---|---|
| `dist/dx-app-3.0.1.exe` | 4,889,600 | 16:43:41 | `EC40D3884C479DD7F3DC08DDF73A2E4BCFA3C3AAE911F99E03DBD6CD4F72E19D` |
| `dist/DroidExtend-Setup-3.0.1.exe` | 28,167,575 | 16:43:59 | `813D3ED0AD70BE81624F108FD6168FE9456E9149159C6B770443966AE53A8F41` |
| `dist/DroidExtend.apk` | 157,987 | 16:43:40 | `16E12E676EA69B33A4C7F63C28EC443A7B12A7C25B4A67071AE605382900D969` |
| `dist/DroidExtend.apk.idsig` | 5,638 | 16:43:40 | `A4418C57619A9188489A77B1BCFE33ACDB887CD9169870B2DD2624804B9EABF8` |
| `dist/notes-3.0.1.release.md` | 32,413 | 17:27:55 | `1F9ED244275080015EB7F08816F65E3DF7DF45750ED599AF9435EE07A173FD9E` |
| `dist/Stage11-AcceptanceReport-zh.md` | 85,276 | 17:10:52 | `80D2EF250390F6662E6EC90884DEDE969EC4B0CD83DBC5CD7B8F6884CA804CB1` |
| `dist/Stage11-AcceptanceReport-en.md` | 80,056 | 13:56:29 | `55BFA21EBE2D0D73242CF6491E7136101B5A079EF2794479987D9941BF91847E` |
| `dist/Stage11-Evidence-and-Release.zip` | 21,037,028 | 17:14:19 | `035F541B5CB6B754DE59B3FE286A6E252ABB33E81FCC05DC57E5F3F30EA0C14C` |

- 与 `docs/evidence/stage11/build/artifact-check.txt`（16:57）逐项一致：Setup `813D3ED0…`、exe `EC40D388…`、APK `16E12E67…`、idsig `A4418C57…`、notes 当时 30,991 B `DF2D8D61…`；notes 于 17:27:55 更新为 32,413 B `1F9ED244…`（补入稳定性结果与最终数字），索引/ZIP 需随本次定稿与 notes 最终版重建（MINOR-5）。
- APK：`aapt2 dump badging` 为 `com.droidextend` versionCode 77 / versionName 3.0.1、sdk 21 / targetSdk 34；`apksigner verify --verbose` 独立复核（验证员在副本重建 APK 上执行）：v1/v2/v3 true、v3.1/v4 false、1 signer、exit 0。验证员 13:23 副本重建 APK 字节一致 `16E12E67…D969`。
- 旧版 3.0.0 资产保留：Setup `E659456F…8C5F`、exe `C384A023…DB77`。
- `dist/notes-3.0.1.release.md` 已修正：第三方许可“现为 247 行、13,916 B（8 节），阶段 10 收尾时 249 行/14,074 B”；`构建手机端 APK.bat` 为 UTF-8 无 BOM + `chcp 65001`（446 B）；稳定性 PASS 数字已写入；3.0.1 产物哈希与最终一致。

## 2. 独立门禁复跑（主树 rust/）

| 门禁 | 验证员 14:14 独立复跑（gui.rs `CF0C2152…`） | lead 16:45–16:46 归档（`docs/evidence/stage11/gates/`，已核对内容） |
|---|---|---|
| `cargo fmt --all -- --check` | exit 0（0 B） | exit 0（0 B，`fmt.txt` `E3B0C442…`） |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | exit 0（仅 PS 进度噪声） | exit 0（216 B，无警告，`167003F9…`） |
| `cargo test --workspace --all-targets --offline` | exit 0；31 个 `test result:` 行合计 **1367 passed / 0 failed / 0 ignored** | exit 0；31 段合计 **1367 passed / 0 failed / 0 ignored**（`cargo-test.txt` 95,241 B `0C683F38…`） |
| `cargo xtask verify-version` | exit 0；`PASS (3.0.1, versionCode 77, 24 literals checked)` | exit 0（65 B，`77551FE5…`） |
| `cargo xtask check` | exit 0；`Result: PASS - 39 suites; 1367 passed; 0 failed; 0 ignored` | exit 0；`PASS - 39 suites; 1367 passed; 0 failed; 0 ignored`（`xtask-check.txt` 99,476 B `4265C7B5…`） |

- `exitcodes.txt`（`927DE4B6…`）：fmt/clippy/cargo-test/xtask-check/verify-version 5 项全部 exit=0。
- 验证员 14:14 日志：`D:\probe_test\stage11-verify\logs\final-fmt.log`（0 B）、`final-clippy.log`（984 B）、`final-test.log`（194,204 B，1367 passed）。
- xtask 测试数核对：`cargo-test.log` 的 31 个 test-result 行与 `Running` 行确认 xtask 为 lib 86 + `stage9_packaging` 24 + `vdd_install_cmd` 20 = 130，与 notes/文档一致。
- 16:09 `app.js` 只影响内嵌前端资源（`include_str!`），不改变 Rust 源码/单测集合；lead 16:45 重新跑出的 1367 passed 与 14:14 独立复跑数值一致。

## 3. 副本独立构建与可复现性（副本基于 12:36–14:12 工作树）

副本 `D:\probe_test\stage11-verify\repo`（robocopy 排除 `rust/target`、`.git`、`dist` 等后复制 `.git`，未提交改动齐全）。`CARGO_TARGET_DIR=D:\probe_test\stage11-verify\target`。

### 3.1 APK：字节级可复现（PASS）
- 副本 `cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- build apk`（`build-apk-copy.log`）exit 0；产出 157,987 B SHA256 `16E12E676EA69B33A4C7F63C28EC443A7B12A7C25B4A67071AE605382900D969`，**与主树 dist 最终 APK 完全一致**；`.idsig` 5,638 B `A4418C57…ABF8` 亦同。7 步（JVM tests→aapt2→javac→D8→miniz_oxide 固定 1980-01-01 时间戳→zipalign `-f -p 4`→apksigner sign+verify）为确定性构建。

### 3.2 EXE：内容一致，仅 24 字节链接器元数据差异（OBS-1）
- 副本 `xtask build exe`（`build-exe-copy.log`）exit 0，产出 4,886,528 B `6CC8D3D8C454767DC314FF9CF825C4E16A13901C8344EE126432604361288B37`；与当时主树 12:36 exe `065B1B44…45F3` 仅差 24 字节。`cmp_exe2.py` 证实差异仅在 PE COFF `TimeDateStamp`、调试目录时间戳与 CodeView RSDS PDB GUID；不改源码二次构建复用产物、哈希不变。**最终 `EC40D388…` 未在副本重跑（GAP-5/UNVERIFIED-3）。**

### 3.3 Setup 与 notes
- 验证员未独立重跑 `xtask build installer`（ISCC 存在：`%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe`，dry-run available=true）；最终 Setup `813D3ED0…8F41` 已核对哈希/大小/mtime 与 `artifact-check.txt` 一致，标 UNVERIFIED-3。

## 4. dry-run 零副作用与 auto-release 拒绝非 beta

副本执行（日志 `D:\probe_test\stage11-verify\logs\`）：
1. `xtask build all --dry-run --json`（`dry-build-all.log`）exit 0：4 步 plan（apk/exe/installer + 汇总）；apk 9 子步骤，javac available=true；exe `build -p dx-app --release --offline`；installer ISCC available=true。
2. `xtask release 3.0.1 --notes <主树 notes> --dry-run --branch rust-rewrite`（`dry-release.log`）exit 0：tag `v3.0.1`、prerelease=false、version literals PASS、assets 列 Setup/APK 与额外 4 个 `--asset`（共 6 资产）。
3. `xtask auto-release 3.0.1 --notes <…> --dry-run` exit 1：`ERROR: xtask auto-release only handles beta versions; use xtask release for stable releases: 3.0.1`（正确拒绝）。
4. 三次执行前后副本 `git status`、`dist` 哈希、HEAD 完全不变，tags 数 58 不变；代码审查确认 `--dry-run` 在 token 读取/git/网络/写版本之前返回。

### 4.1 发布资产命令对齐
- 旧 `tools/release.py` 默认资产 = Setup + APK，额外 `--asset`；新 `release.rs` 默认 [Setup, APK] + extra，不自动加 dx-app（与旧 release 一致）；`autorel.rs:438-463` 自动补 dx-app。lead 发布命令传 4 个额外 `--asset`（dx-app、zh/en 报告、证据 ZIP），共 6 资产。发布后核对名称/大小/SHA256/latest/CI（UNVERIFIED-1，发布后回填）。

## 5. xtask 代码审查

### 5.1 build.rs（74,690 B `302B9E47…`）
- APK 7 步、exe、installer 流程与事实一致；APK 打包 `miniz_oxide` 固定 1980-01-01，随后 `zipalign -f -p 4`、`apksigner sign` 并立即 verify。
- JDK 顺序：`JAVA_HOME` → `%USERPROFILE%\.minecraft\runtime\java-runtime-delta`（及 alpha）→ Adoptium/Java/Microsoft jdk17/21 → PATH `javac`（OBS-2：依赖 Minecraft 运行时；CI 无 JDK 仅 dry-run）。
- 缺 keystore 时 `keystore_guard_message` 拒绝自动生成并提示 `DX_KEYSTORE`/`DX_KS_PASS`/`DX_KS_ALIAS`/`--debug`，不写文件；默认 alias/password `droidextend`，可 env 覆盖。`--dry-run` 不创建 `dist`；`--json` 可机读。

### 5.2 release.rs（111,960 B `75BC8263…`）
- `set_version` 更新 8 文件/24 字面量；仅版本串变化时 versionCode +1；`verify-version`/`stale_pin_refs` 校验残留。
- beta 强制三行「⚠️极度不建议更新该beta版」；notes 开头已有 `## 校验`/`### 校验` 跳过，否则正文追加校验表（不写回本地 notes）。
- `execute_release`：`--dry-run` 在 token/git/写入前返回；非 dry-run 校验 notes 与 extra assets 存在；`perform_release`：read_token → set_version → 可选 build all → 校验 Setup/APK → 资产重名检查 → `git add -A` → commit → annotated tag（已存在复用）→ push 分支（one-shot token URL）→ 系统 `curl.exe`（`--config -` 经 stdin 传 Authorization，token 不进 argv；默认 `--noproxy *`；payload `--data-binary @临时文件`）创建/复用 tag 与 release、逐资产跳过已存在或上传。
- token 优先级：`GITHUB_TOKEN` → `%USERPROFILE%\.config\droidextend\github.token` → `%LOCALAPPDATA%\DroidExtend\github.token`。
- 约 72 个 release 相关单测覆盖 dry-run 零副作用、缺文件错误、校验表追加/跳过、token 优先级、secret redaction。OBS-3：`git push` token 在 argv URL；OBS-4：push 先于 API，API 失败后依赖幂等重跑。

### 5.3 autorel.rs（58,262 B `4A0DB179…`）
- 仅 beta（非 beta 正确报错）；`--next` 递增 beta.N；`--no-bump` 不一致报错。
- gate 顺序 build 模式：fmt → clippy → `build all` → `cargo test --workspace --all-targets` → `xtask check` → 产物校验；`--no-build` 先校验产物再静态门禁；`--skip-gates` 仅 build/verify 之一。构建后自动补 `dx-app-<ver>.exe` 资产；`verify_release_api` 校验 prerelease、beta 警告、每资产 size/sha256、最新版指向；真实 API 交互标 UNVERIFIED-1。

### 5.4 与旧 Python 行为对照
- 版本字面量 25→24（删 `host/version.py`），唯一来源 `rust/Cargo.toml`。旧 release/auto_release 默认资产、notes 解析、beta 警告、门禁顺序在新实现保留；未发现功能回归。旧 Python 测试迁为 `stage9_packaging.rs` 24 tests、`vdd_install_cmd.rs` 20 tests。

## 6. CI、文档与 Python 移除

- `.github/workflows/rust.yml`（87 行）：无 Python 步骤；`windows-latest`、`working-directory: rust`；toolchain 1.100.1 + rustfmt/clippy；fmt、clippy `-D warnings`、`cargo test --workspace --all-targets`、dx-app `--version/--help`、xtask `version/verify-version/hash/build-info`、`build apk|exe|installer --dry-run`、`release --dry-run`（`continue-on-error: true`）、`xtask check`。CI 未装 JDK（APK 只 dry-run）；`ci.yml` 版本守卫读 `rust/Cargo.toml`，无 Python 依赖。
- `AGENTS.md` 已重写为无 Python 版本；`CONTRIBUTING.md`、`PULL_REQUEST_TEMPLATE.md`、`SECURITY.md`、`tools/toolchain.lock.json`、`tools/vdd_uninstall.ps1`、`第三方组件许可.txt` 已同步（许可 8 节/247 行/13,916 B，`B6B5046A…`）。
- **MINOR-2 已关闭**：`dist/notes-3.0.1.release.md`（17:27:55，32,413 B `1F9ED244…`）已把许可数字写为 247 行/13,916 B（保留 3.0.0 历史 249/14,074）；`README.md`/`README.en.md`/docs 同步。首轮 notes（16:40）曾误写“249 行/14,074 B”和 bat“GBK 包装”，已于 16:57/17:00/17:27 修正（OBS-11）。
- **`构建手机端 APK.bat`**：446 B，UTF-8 无 BOM（首字节 `@ec`），`chcp 65001`，包装 `cargo run --offline --manifest-path … -p xtask -- build apk %*`；验证员读字节/内容确认，lead 以 `cmd /c` 实测通过并重建同 SHA APK（原 UNVERIFIED-2 关于 GBK 的前提已不成立）。
- Python 移除：`git ls-files '*.py'` 仅剩历史证据脚本；`host/`、`tools/*.py`、`android/*.py`、`tests/*.py` 均不在索引。工作树 ignored 残留（`host/`、`tests/__pycache__`、`_internal`、`_runtime`、旧 `DroidExtend.exe`、`settings.json` 等）不打包不进 git（OBS-5）。

## 7. MINOR-1（自启项归属保护）与最终修订

- **最终代码审查**（`rust/dx-app/src/cli/gui.rs` 137,104 B `CF0C2152…`，diff +824/−62）：
  - `sync_autostart(&mut self, reason: AutostartSyncReason)`（:802）区分 `Startup / SettingChanged / UserAutostartOn / UserAutostartOff`；每次查询 `schtasks /Query /TN DroidExtend /FO LIST /V` 与 `reg query HKCU\…\Run /v DroidExtend`，解析命令并判定 `AutostartEntryState{Absent, Owned, Foreign}`：仅命令首 token 规范路径等于当前 exe（或旧 python/py/…/mshta 脚本位于当前安装目录内）为 Owned。
  - `autostart_action`（:1730）：`!want` 只删除 Owned 的 task/Run，Foreign 保留（`foreign_kept` 并通知 `UserAutostartOff`）；`want && any_foreign && !force_write` → `KeepForeign`（启动/设置变更不覆盖其它副本的条目，记录「检测到其它副本的开机自动启动项（…），已保留未改动。」，want=true 追加「本次未写入本副本…」）；仅 `UserAutostartOn`（force_write）强制 `schtasks /Create /F /SC ONLOGON /TN DroidExtend /RL HIGHEST /TR "<exe>" gui …`，失败回退 `reg add`，仅当 Run 为 Owned 时 `clear_run`；`UserAutostartOff` 删除 Owned 并通知保留 Foreign。
  - 调用点：启动 `gui.rs:3388` `sync_autostart(Startup)`；设置变更 `:1376-1382` 按 `(field, previous_autostart, autostart)` 派生 `UserAutostartOn/Off/SettingChanged`。
  - 9 个 `autostart_*` 单测（含 `autostart_isolated_copy_keeps_installed_entry_on_startup`、`autostart_installed_copy_removes_own_entry`、`autostart_enable_writes_current_exe_command`），14:14 最终工作树 `cargo test` 通过。
- **真机 MINOR-1 证据（最终 exe `EC40D388…`）**：`docs/evidence/stage11/real-device/real-full/minor1/minor1.json`（22/22，含 Phase B autostart=false 保留外来 Run、Phase B2 autostart=true 仍保留外来项并追加「本次未写入本副本…」日志、Phase C 显式开启→非提权 `schtasks /Create /ONLOGON /RL HIGHEST` 返回 Access denied→回退写 `HKCU\…\Run` 当前 exe 值并记录日志、显式关闭→删除、cleanup clean）。验证员复算 `real-full/summary.json` 中 minor1 22/22 全 true。历史 `e2e/minor1/registry_test.json`（旧 exe `065B1B44…`，13:22）phase B 通过、phase C 自动化未点中（`pass=false`，唯一 false `log_not_written_this_copy` 是脚本预期错误）仅作历史记录，已被真机 22/22 取代。
- **结论**：MINOR-1 关闭；**GAP-1 关闭**（真实 UI 显式开/关自启与非提权回退由真机 minor1 22/22 + 9 单测证明）。

## 8. 真窗 e2e、真机多轮与 40 分钟稳定性

### 8.1 真机多轮（real-full，exe `EC40D388…` 与 dist 同一文件）
- `docs/evidence/stage11/real-device/real-full/summary.json`：16:32:51–16:38:55，exe `ec40d388…e19d`；**6 阶段 163/163 全 true、error 全 null**：mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26（含 auto_off 关闭时跳过）、ui 20/20（页面/弹窗/测试通知/ask 弹窗取消/退出）、minor1 22/22。
- 覆盖：镜像原分辨率 2560x1600 完整显示（绿窗 bbox 误差 0/−1 px）、手势（tap×3、outside tap 不映射安全区、双击、长按右键、拖动）、触摸关/开（关时 cursor 不变、开后点按恢复；已知边界：关闭再打开后首次点按用于重连不生效，与 3.0.0 同 classes.dex）、自动投屏、设置页复选框（`app.js` pump 修复后 `set` 后取得新 snapshot）、重复启停、退出 0 无残留。
- 证据已复制 `docs/evidence/stage11/real-device/real-full/`（64 文件 16,085,542 B）与 `real-device/`、`real-mirror-fix/`、`touch-probe/`、`ui-probe/`；验证员逐文件 SHA256 比对复制件与 probe 源一致（128/130 静态文件一致，余 2 个为 live 稳定性文件）。8 张手机截图存在。

### 8.2 40 分钟 GUI 稳定性（PASS）
- 证据 `docs/evidence/stage11/real-device/stability/`（16 文件 555,864 B，17:26:17 复制；验证员与 probe 源 16/16 SHA256+大小一致）：`STABILITY.md`、`stability.json`、`stability-status.json`、`stability.csv`、`stability-samples.jsonl`、`run.log`、`run.out`、`DroidExtend.log`、`screens/` 8 张。
- 时间：**16:44:40 启动，16:44:41 窗口出现（0.31 s），17:24:44 结束，实际 2403.8 s**（planned 2400 s）；exe `EC40D388…`（4,889,600 B）。
- 独立复算 `stability.json`：`pass=true`，17 checks 全通过；samples 80；window_alive 80/80 (1.0)；responsive 80/80 (1.0)；unresponsive 0；crash 0；RSS first 26.44 / last 27.19 / peak 27.38 / mean 26.97 MB（delta +0.75 MB）；CPU 均值 0.86%（总 20.42 s）；threads 15→10（峰值 15）；handles 354→349（峰值 355）；interactions 7/7（settings_open_close×2、move_window×2、minimize_restore×2、about_open_close×1，均 ok=true 且响应）；screenshots 8/8 非空白（min stddev 20.35）；WM_CLOSE exit 0 / 0.2 s、无残留进程、final_log_lines 9、`[ERR]` 行 0。
- **GAP-3 关闭**（最终 exe 的 40 分钟 GUI/WebView2 稳定性 PASS；范围=无手机真窗 GUI/WebView2 稳定性 + 轻交互，不含真机流式稳定性；真机多轮见 §8.1）。

### 8.3 真窗 smoke 与历史轮（旧 exe，仅历史）
- `docs/evidence/stage11/e2e/smoke.json`（SHA `805EDDCD…`，13:19，exe `065B1B44…`）：`pass=true`，窗口 0.20 s、ready 0.40 s、11 张 1322×988 非空白截图、更新弹窗拒绝分支存活退出 0。
- `real-device/real-device`（13:35，旧 exe `065B1B44…`，pass=true，16 checks，mirror 1920x1080@60）、`real-mirror-fix`（14:11，旧 `ACB5BC79…`，20/22 true，前两项 adb daemon 启动 Permission denied 竞态，非产品失败）、`ui-probe`/`touch-probe` 为排查过程证据。

### 8.4 证据索引与归档（快照核对）
- `docs/evidence/stage11/EVIDENCE-INDEX.md`（34,638 B）与 `INVENTORY.txt`（28,352 B）为 **17:14:19** 快照；`SUMMARY.md`（2,944 B，17:14:19）载 208 文件/23,496,875 B；`Stage11-Evidence-and-Release.zip`（21,037,028 B，`035F541B…`，17:14:19）。**17:14 快照早于稳定性最终结果（17:24:44）、notes 17:27:55 最终版与本报告定稿**：其中 stability 组为进行中（7 文件 268,829 B），verifier-report 为 14:18 版（35,486 B），英文验收报告 13:56 旧版。lead 已承诺在本报告定稿后同步 §4.5/§4.6/英文报告并重建 SUMMARY/EVIDENCE-INDEX/INVENTORY/ZIP（MINOR-5）。 另：lead 已按本报告审计前事实把 docs 中英文验收报告刷新到 17:33:06（CN 86,494 B `6DC4E1E5…`、EN 107,229 B `A98A27D0…`，均含稳定性 PASS 与 163/163）；`dist/` 的验收报告复制件与索引/ZIP 仍为旧快照，待 MINOR-5 重建。
- 验证员 14:18 中间稿写 89 文件/3,058,065 B 为旧 ZIP 快照，已由 17:14 的 208 文件快照取代。

## 9. 发现分级

**BLOCKER：0；MAJOR：0（在已验证范围内）。** 无未关闭 BLOCKER/MAJOR。发布后状态追加：**MINOR-5 已关闭**（17:48 重建索引/ZIP 并随 v3.0.1 发布，验证员全量校验通过）；新增 **MINOR-6（已修复）**——发布 commit 的 CI 失败于 xtask 工具测试 CRLF 处理，修复提交 `a7e9d90` 后 CI success，不影响已发布产物；其余 MINOR/OBS/GAP/UNVERIFIED 状态见下。

- **MINOR-1（已关闭）**：自启项归属保护（隔离副本不删已安装副本全局自启）由源码 + 9 单测 + 真窗 phase B + 真机 minor1 22/22（含显式开/关与非提权回退）证明；**GAP-1 关闭**。
- **MINOR-2（已关闭）**：notes 许可数字已改为 247 行/13,916 B（保留 3.0.0 历史 249/14,074 B），README/docs 同步；bat 表述已改为 UTF-8 无 BOM + `chcp 65001`。
- **MINOR-3（已关闭）**：最终 3 产物已在 16:44 重建并与真机所用 exe 同一文件（`EC40D388…`）；实测哈希/大小/mtime 与 `artifact-check.txt` 一致；real-device（real-full/stability 等）已复制且 SHA 与 probe 源一致；APK 副本字节复现。
- **MINOR-4（已关闭）**：docs CN/EN 已把差异计数更新为 43 文件 +1,466/−3,687、`gui.rs` +824/−62、`app.js` +31/−18，测试数 1367/39 suites/24 literals 与实测一致。
- **MINOR-5（已关闭，发布前归档刷新）**：17:48 重建并封包后验证员只读全量核对——`dist/Stage11-Evidence-and-Release.zip` 21,217,298 B（17:48:32）`2633D09EADBEE0325216FBB016F4E8E00E6B66BEA8F8CB71E7E5E89D993EB6DE`；ZIP 221 条目（220 载荷 + `MANIFEST.sha256`）：220/220 载荷与磁盘文件字节 SHA256 一致，MANIFEST 220/220 哈希+大小匹配，`docs/evidence/stage11` 无遗漏文件；含 verifier-report 40,706 B `8AEEAB04…399A`、stability 16 文件/555,864 B、real-full 64 文件/16,085,542 B、notes 32,413 B `1F9ED244…FD9E`。索引/摘要：`EVIDENCE-INDEX.md` 36,022 B `B1416C8C…4327`、`INVENTORY.txt` 29,606 B `DA0DEB69…1A78`、`SUMMARY.md` 3,588 B `CB8E051A…5A5F`（217 文件/23,810,329 B）。docs 与 dist 报告字节一致：中文 88,636 B `C58E1851AB86E299F15DC6D8DB1243467F4AF35A09BEFA05A6320527DB6B8392`、英文 110,527 B `DE561974002B8DC853C60140771D702603B29025EE6E7494EEC11D6AFCB830C0`。
- **MINOR-6（已修复，发布后 CI-only xtask 工具缺陷）**：发布 commit `0278e50` 的 Rust CI run 50472960871（https://github.com/Blank2007/DroidExtend/actions/runs/50472960871 ，17:51:54–17:55:14）conclusion=failure：fmt（第 4 步）与 clippy（第 5 步）通过，`cargo test --workspace --all-targets`（第 6 步）唯一失败测试 `release::tests::set_version_same_version_does_not_bump_code_or_rewrite`（xtask bin 85 passed/1 failed；`changed: ["rust/dx-core/src/version.rs"]`）。根因：GitHub `windows-latest` checkout 为 CRLF，`rust/xtask/src/release.rs:589`（`rewrite_version_rs`）重建 `current.is_prerelease()` 行时只保留 `\n` 丢掉 `\r`，导致同版本 `set_version` 误报变更（验证员以同算法模拟：LF 输入无变更；CRLF 输入第 294 行 14,484→14,483 B，changed=true）。仅测试/工具代码问题，不影响已发布产物（本地 LF 工作树全绿）。修复提交 `a7e9d90ce13618a73c3e8d96f2f50b808b5efb9d`（18:11:03，1 文件 +27/−1）：保留 LF/CRLF 行尾并新增 `set_version_same_version_is_a_noop_on_crlf_checkout` CRLF 回归测试；CI run 50474774336（https://github.com/Blank2007/DroidExtend/actions/runs/50474774336 ，18:11:35–18:15:02）**success**。验证员只读复核提交 diff 并独立复跑 `cargo test -p xtask --offline` exit 0；lead 复跑修复后本地门禁 fmt/clippy exit0、cargo test 31 套件 **1368 passed / 0 failed / 0 ignored**（xtask 单元 87，较发布前 +1 新测试）、xtask check 39 suites/1368、verify-version PASS。tag `v3.0.1` 保持指向 `0278e50` 不变（发布不可变），修复提交不改变 dist 快照。
- **OBS-1**：`xtask build exe` 独立链接间仅 24 B PE 时间戳/PDB GUID 差异；APK 字节级可复现。
- **OBS-2**：JDK 查找依赖 `%USERPROFILE%\.minecraft\runtime\java-runtime-delta` 后备；CI 未装 JDK，仅 dry-run。
- **OBS-3**：`git push` token 位于 argv URL；curl API token 经 stdin 不进 argv。
- **OBS-4**：push 先于 release API，API 失败后依赖幂等重跑。
- **OBS-5**：主树存在 ignored 残留（`host/`、`tests/__pycache__`、`_internal`、`_runtime`、旧 `DroidExtend.exe` 等），不在 git 索引。
- **OBS-6**：`release.rs` 校验表检测只匹配 notes trim 后开头 `## 校验`/`### 校验`。
- **OBS-7（已关闭，历史）**：发布前全部阶段 11 改动未提交、验证基于工作树；最终已入 commit `0278e50`（17:51:41）并由发布后 CI/发布事实核对补齐，修复提交 `a7e9d90`。
- **OBS-8**：`real-mirror-fix` 的 `pass=false` 是 adb daemon 启动竞态（`TEMP` 下 `adb.log` Permission denied）导致前两项探测为空，非产品失败；其余 20/22 项为 true。
- **OBS-9**：`real-device.json`（第 1 轮）为旧 exe `065B1B44…`、mirror 1920x1080@60；最终多轮为 `EC40D388…`、mirror 原分辨率 2560x1600；不同 exe 不能混作同一版本证据。
- **OBS-10**：稳定性开始时间以 `STABILITY.md`/`stability.json` 为准为 16:44:40（窗口 16:44:41 出现），lead 16:49 消息中的 16:44:46 是脚本等待日志时间，已在 notes/报告统一为 16:44:40。
- **OBS-11**：16:40 首版刷新 notes 曾误写 bat“GBK 包装”与许可“249 行/14,074 B”；16:57/17:00/17:27 已修正；验证员读字节确认 bat 为 UTF-8 无 BOM + `chcp 65001`。
- **GAP-1（已关闭）**：真实 UI 自启开关/非提权回退由真机 minor1 22/22 覆盖。
- **GAP-2（开放）**：安装包/升级/卸载真实 UAC 流程未验证（沿用阶段 10 边界；3.0.1 安装器逻辑未改）。
- **GAP-3（已关闭）**：最终 exe 40 分钟 GUI 稳定性 PASS（16:44:40–17:24:44，2403.8 s，80/80 采样存活/响应，7/7 交互，8/8 截图非空白，RSS +0.75 MB，exit 0 无残留）。
- **GAP-4（已关闭）**：真机多轮 real-full 6 阶段 163/163、`real-device`/`real-mirror-fix`/`touch-probe`/`ui-probe` 已落盘 `docs/evidence/stage11/real-device/`；验证员独立复算并核对哈希。
- **GAP-5（开放）**：最终修订（`gui.rs CF0C2152…` + `app.js 9BA5DA26…` / release exe `EC40D388…` / Setup `813D3ED0…`）未在验证副本重跑 `build exe`/`build installer`；已实跑真机 163/163、稳定性与 lead 门禁。
- **UNVERIFIED-1（已关闭）**：发布后经 GitHub API 独立核对——release 488964569、tag `v3.0.1`（annotated tag 对象 `7102ef1b0dce93b2fc1d57f7f132a9552b5ff6c0`→commit `0278e50e…`）、6 资产 size/digest 与本地逐一一致、`releases/latest`=`v3.0.1`、正文 27,069 字符末尾「### 校验」表 6 资产与本地一致；CI：发布 commit run 50472960871 failure（唯一 xtask CRLF 测试，见 MINOR-6），修复提交 `a7e9d90` run 50474774336 **success**。详见 §10.1。
- **UNVERIFIED-2（已关闭）**：`构建手机端 APK.bat` 的 UTF-8 无 BOM + `chcp 65001` 已由验证员读字节确认，lead `cmd /c` 实测通过；原“GBK/chcp 936 实测”前提不成立。
- **UNVERIFIED-3（开放）**：验证员未独立重建最终 Setup 与最终 `EC40D388…` exe；16:09 `app.js` 改动后的门禁由 lead 16:45–16:46 复跑、验证员仅核对日志内容与 exit code（14:14 独立门禁在 gui.rs 最终版上通过）。
- **UNVERIFIED-4（部分关闭）**：真实 GitHub Actions CI 已在发布后经 API 核对（发布 run 失败→修复 run 成功，见 MINOR-6/§10.1）；**真实 UAC 安装/升级/卸载仍未验证**（同 GAP-2）。

## 10. 结论（最终）

在本地可验证范围内：**PASS（带边界）**。xtask 构建/发布/自动发布、Python 工具移除、MINOR-1 归属保护、mirror 完整分辨率与设置页状态同步修复通过门禁（fmt/clippy/test 1367 passed、xtask check 39 suites、verify-version 24 literals）与产物核验；APK 字节级可复现；dry-run 零副作用、auto-release 拒绝 stable；真机多轮 6 阶段 **163/163**（exe 与 dist 同一文件 `EC40D388…`）与 40 分钟 GUI 稳定性 **PASS**（2403.8 s、80/80 存活响应、7/7 交互、8/8 截图非空白、RSS +0.75 MB、exit 0 无残留）已独立复算证据并核对哈希；notes 许可数字/编码表述已修正；MINOR-1/2/3/4 关闭，GAP-1/3/4 关闭，阶段 10 遗留 MINOR-1 关闭。

发布后追加（18:20）：v3.0.1 已于 2026-12-19 17:52:04（+08）发布（release 488964569），6 资产大小/SHA256 与本地一致、latest=v3.0.1、正文校验表一致（§10.1）；MINOR-5 关闭。发布 commit `0278e50` 的 CI 在 xtask 工具测试暴露 CRLF 回归（MINOR-6，仅测试工具代码、不影响产物），修复提交 `a7e9d90` 后 CI run 50474774336 **success**；修复后本地门禁 1368 passed（+1 CRLF 回归测试）。最终结论保持 **PASS（带边界）**：无未关闭 BLOCKER/MAJOR；开放项为 GAP-2（真实 UAC）、GAP-5（最终 Setup/exe 副本独立重建）、UNVERIFIED-3（同前）、UNVERIFIED-4（仅剩真实 UAC）。

**发布与发布后事项**：MINOR-5 已关闭——17:48 最终中英文验收报告已同步 docs/dist，`SUMMARY.md`/`EVIDENCE-INDEX.md`/`INVENTORY.txt` 与 `Stage11-Evidence-and-Release.zip`（21,217,298 B `2633D09E…B6DE`，220/220 载荷与磁盘一致、MANIFEST 220/220 匹配）在发布前重建并随 release 上传，6 资产 size/SHA256 与本地/正文校验表一致。发布 commit `0278e50` 的 CI 失败已由 `a7e9d90` 修复并转绿（MINOR-6，CI-only 工具缺陷）。**仍开放边界**：GAP-2 / UNVERIFIED-4（真实 UAC 安装/升级/卸载未执行）、GAP-5 与 UNVERIFIED-3（验证员未在副本独立重建最终 Setup 与 `EC40D388…` exe；该产物已实跑真机 163/163、40 分钟稳定性与 lead 门禁）。

### 10.1 发布事实与 CI 附录（发布后回填，18:20 定稿）

以下事实由 lead 发布后提供，验证员于 18:00–18:18 经 GitHub API（只读）独立核对；记录在 `D:\probe_test\stage11-verify\release_info.py`、`release_body.py`、`ci_latest2.py`、`release-body-v3.0.1.md`、`crlf-sim.txt`。

- **发布身份**：tag `v3.0.1` → annotated tag 对象 `7102ef1b0dce93b2fc1d57f7f132a9552b5ff6c0` → commit `0278e50e324c81adb9caa6612dc0354e50f68b56`（17:51:41，标题「DroidExtend 3.0.1 — 阶段 11：工具链迁入 Rust、移除 Python 开发工具，并修复镜像分辨率与设置页状态同步」）；release id 488964569，URL https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.1 ，name「DroidExtend 3.0.1」，draft=false、prerelease=false，published_at `2026-12-19T09:52:04Z`（17:52:04 +08）；`releases/latest`=`v3.0.1`（`/releases/latest` API 返回同 URL/tag）；`target_commitish`=`0278e50e…`；正文 27,069 字符、144 行，含「### 校验」表 6 行，与 6 资产 API digest 及本地文件逐一一致。
- **6 资产（API `name` / `size` / `sha256` 与已验证本地产物逐一一致）**：
  - `DroidExtend-Setup-3.0.1.exe` 28,167,575 B `813D3ED0AD70BE81624F108FD6168FE9456E9149159C6B770443966AE53A8F41`
  - `DroidExtend.apk` 157,987 B `16E12E676EA69B33A4C7F63C28EC443A7B12A7C25B4A67071AE605382900D969`
  - `dx-app-3.0.1.exe` 4,889,600 B `EC40D3884C479DD7F3DC08DDF73A2E4BCFA3C3AAE911F99E03DBD6CD4F72E19D`
  - `Stage11-AcceptanceReport-zh.md` 88,636 B `C58E1851AB86E299F15DC6D8DB1243467F4AF35A09BEFA05A6320527DB6B8392`
  - `Stage11-AcceptanceReport-en.md` 110,527 B `DE561974002B8DC853C60140771D702603B29025EE6E7494EEC11D6AFCB830C0`
  - `Stage11-Evidence-and-Release.zip` 21,217,298 B `2633D09EADBEE0325216FBB016F4E8E00E6B66BEA8F8CB71E7E5E89D993EB6DE`
- **CI 事实（如实记录，MINOR-6）**：
  - 发布 commit `0278e50` 的 Rust CI run **50472960871**（https://github.com/Blank2007/DroidExtend/actions/runs/50472960871 ，17:51:54–17:55:14）**conclusion=failure**：第 4 步 fmt success、第 5 步 clippy success、第 6 步 `cargo test --workspace --all-targets` failure（仅 `release::tests::set_version_same_version_does_not_bump_code_or_rewrite` 失败，xtask bin 85 passed/1 failed，断言输出 `changed: ["rust/dx-core/src/version.rs"]`；其余测试二进制均通过），后续步骤 skipped。
  - 根因：GitHub `windows-latest` checkout 为 CRLF；`rust/xtask/src/release.rs:589` 在重建含 `current.is_prerelease()` 的行时只保留 `\n`，丢掉 CRLF 的 `\r`，导致同版本 `set_version` 把 version.rs 误判为已修改。验证员以同一算法模拟（`crlf-sim.txt`）：LF 输入 `changed=false`；同一 version.rs 转 CRLF 后第 294 行 14,484→14,483 B、`changed=true`。该缺陷只影响 xtask 工具测试/CRLF 检出下的空操作，不影响已发布产物。
  - 修复提交 `a7e9d90ce13618a73c3e8d96f2f50b808b5efb9d`（18:11:03，短 `a7e9d90`，标题「fix(xtask): preserve CRLF endings when rewriting version assertions」，1 文件 +27/−1：保留 LF/CRLF 行尾并新增 `set_version_same_version_is_a_noop_on_crlf_checkout` CRLF fixture 回归测试）；已推送，CI run **50474774336**（https://github.com/Blank2007/DroidExtend/actions/runs/50474774336 ，18:11:35–18:15:02）**conclusion=success**（GitHub API 核对）。
  - 修复后本地门禁（lead 复跑）：fmt=0、clippy=0、`cargo test --workspace --all-targets` 31 套件 **1368 passed / 0 failed / 0 ignored**（xtask 单元 87，较发布前 1367 多 1 个 CRLF 回归测试）、`xtask check` PASS 39 suites/1368、verify-version PASS (3.0.1, vc77, 24 literals)。验证员复核提交 diff 并独立复跑 `cargo test -p xtask --offline` exit 0（20 vdd_install_cmd 测试全过，含编译新回归测试）。
  - tag `v3.0.1` 保持指向 `0278e50` 不变（发布不可变）；`a7e9d90` 为纯测试工具修复，不改变产品产物与 dist 快照，发布 6 资产校验表不变。
- **附录与封包关系**：随 v3.0.1 上传的 `Stage11-Evidence-and-Release.zip` 内 `docs/evidence/stage11/verifier-report.md` 为 17:34 定稿（40,706 B `8AEEAB04…399A`），已含「发布后回填」口径；本节（§10.1 发布事实/CI 附录）与 §9 的 MINOR-5/6 状态更新是发布后写入 `docs/evidence/stage11/verifier-report.md` 的附录，未回写已发布的 ZIP 资产（以保持 release 校验表与资产不变）。
- **发布后开放项**：GAP-2 / UNVERIFIED-4（真实 UAC 安装/升级/卸载）、GAP-5 / UNVERIFIED-3（验证员未独立重建最终 Setup 与最终 exe）。

## 11. 独立复现命令

```powershell
# 门禁（主树 rust/，只读；TEMP/TMP 指向已有 tmp）
$env:TEMP=$env:TMP='D:\probe_test\stage11-verify\tmp'
Set-Location 'D:\dsh projects\droid-extend\rust'
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo test --workspace --all-targets --offline
cargo xtask verify-version
cargo xtask check
# 副本构建（基于含最新源码的副本；CARGO_TARGET_DIR 独立）
$env:CARGO_TARGET_DIR='D:\probe_test\stage11-verify\target'
cargo run --offline --manifest-path 'D:\probe_test\stage11-verify\repo\rust\Cargo.toml' -p xtask -- build apk
cargo run --offline --manifest-path 'D:\probe_test\stage11-verify\repo\rust\Cargo.toml' -p xtask -- build exe
Get-FileHash 'D:\probe_test\stage11-verify\repo\dist\DroidExtend.apk' -Algorithm SHA256
Get-FileHash 'D:\probe_test\stage11-verify\repo\dist\dx-app-3.0.1.exe' -Algorithm SHA256
# dry-run 零副作用
cargo run --offline --manifest-path 'D:\probe_test\stage11-verify\repo\rust\Cargo.toml' -p xtask -- build all --dry-run --json
cargo run --offline --manifest-path 'D:\probe_test\stage11-verify\repo\rust\Cargo.toml' -p xtask -- release 3.0.1 --notes 'D:\dsh projects\droid-extend\dist\notes-3.0.1.release.md' --dry-run --branch rust-rewrite
cargo run --offline --manifest-path 'D:\probe_test\stage11-verify\repo\rust\Cargo.toml' -p xtask -- auto-release 3.0.1 --notes 'D:\dsh projects\droid-extend\dist\notes-3.0.1.release.md' --dry-run
# 独立 apksigner 核验
& 'D:\dsh projects\droid-extend\tools\sdk\build-tools\34.0.0\apksigner.bat' verify --verbose 'D:\probe_test\stage11-verify\repo\dist\DroidExtend.apk'
# 最终事实核对（17:30）
Get-FileHash 'D:\dsh projects\droid-extend\dist\dx-app-3.0.1.exe','D:\dsh projects\droid-extend\dist\DroidExtend-Setup-3.0.1.exe','D:\dsh projects\droid-extend\dist\DroidExtend.apk','D:\dsh projects\droid-extend\dist\notes-3.0.1.release.md' -Algorithm SHA256
Get-FileHash 'D:\dsh projects\droid-extend\rust\dx-app\src\cli\gui.rs','D:\dsh projects\droid-extend\rust\dx-shell\web\app.js' -Algorithm SHA256
# 证据复算（验证员脚本）
& 'C:\Python314\python.exe' -X utf8 'D:\probe_test\stage11-verify\verify_final_stage11.py'
& 'C:\Python314\python.exe' -X utf8 'D:\probe_test\stage11-verify\analyze_stability11.py'
Get-Content 'D:\dsh projects\droid-extend\docs\evidence\stage11\real-device\stability\STABILITY.md' -Encoding UTF8
Get-Content 'D:\dsh projects\droid-extend\docs\evidence\stage11\real-device\real-full\summary.json' -Encoding UTF8
```

## 12. 状态

- 最终定稿：2026-12-19 17:34（Asia/Shanghai）；发布后附录定稿：2026-12-19 18:20（Asia/Shanghai）。初稿 13:30、中间定稿 14:18；17:34 版纳入 16:44 最终重建产物、16:45–16:46 门禁归档、real-full 163/163、40 分钟稳定性 PASS（16:44:40–17:24:44，2403.8 s）、notes 17:27:55 最终版、MINOR-1/2/3/4 与 GAP-1/3/4 关闭。18:20 附录追加：MINOR-5 关闭（17:48 ZIP/索引全量校验通过，随 v3.0.1 发布）、MINOR-6（发布 commit CI 失败 → 修复 `a7e9d90` → CI success）、§10.1 发布事实（release 488964569、tag v3.0.1、6 资产哈希、latest、正文校验表）、UNVERIFIED-1 关闭、OBS-7 关闭、UNVERIFIED-4 收窄至真实 UAC。
- 本文件由验证员写入。随 v3.0.1 资产上传的 `Stage11-Evidence-and-Release.zip` 内的 verifier-report.md 为 17:34 定稿 40,706 B `8AEEAB04…399A`（含 0 占位符、§10.1「发布后回填」口径）；18:20 发布后附录写入 docs 工作树报告（不修改已发布 ZIP/校验表）。开放项：GAP-2/UNVERIFIED-4（真实 UAC）、GAP-5/UNVERIFIED-3（副本未独立重建最终 Setup/exe）。

## English Summary

Stage 11 independent verification (task-58) for DroidExtend 3.0.1 on branch `rust-rewrite`: pre-release worktree based on `9b92e4f` + Stage 11 changes, committed as `0278e50` and released as tag `v3.0.1` at 17:52:04 (+08); post-release CI fix `a7e9d90`. Scope: Rust `xtask` build/version/release/auto-release migration, Python dev-tool removal, Stage 10 MINOR-1 autostart ownership fix, and the two user-visible fixes found by real-device testing (mirror native resolution, settings checkbox state sync). **Final verdict (17:34 local scope; post-release appendix 18:20, Asia/Shanghai): PASS within local, bounded scope plus verified release facts; BLOCKER 0, MAJOR 0**; published as v3.0.1.

- **Final identity (rebuilt 16:44, re-checked 17:30)**: `dist/dx-app-3.0.1.exe` 4,889,600 B `EC40D3884C479DD7F3DC08DDF73A2E4BCFA3C3AAE911F99E03DBD6CD4F72E19D` (16:43:41) = `rust/target/release/dx-app.exe` (16:15:22) = the stage exe used for `real-full` and stability; `dist/DroidExtend-Setup-3.0.1.exe` 28,167,575 B `813D3ED0AD70BE81624F108FD6168FE9456E9149159C6B770443966AE53A8F41` (16:43:59); `dist/DroidExtend.apk` 157,987 B `16E12E676EA69B33A4C7F63C28EC443A7B12A7C25B4A67071AE605382900D969` + `.idsig` 5,638 B `A4418C57…`; notes 32,413 B `1F9ED244…` (17:27:55). Source: `gui.rs` 137,104 B `CF0C2152…` (13:56:43, +824/−62), `app.js` 53,184 B `9BA5DA26DCB3D294CBBEA78302A8B028DD076B11EEF557429ACDC0E0796BC9E3` (16:09:34, +31/−18). SHA256 of final exe/Setup/APK/idsig matches `artifact-check.txt`; old 3.0.0 assets kept. Pre-release snapshot docs reports/index/ZIP were refreshed at 17:48 before publishing (MINOR-5 closed): final docs/dist reports CN 88,636 B `C58E1851…`, EN 110,527 B `DE561974…`, ZIP 21,217,298 B `2633D09E…B6DE` — 221 entries (220 payload + MANIFEST), 220/220 payload bytes match disk, MANIFEST 220/220 hash+size match, includes 17:34 report 40,706 B `8AEEAB04…399A`, stability 16 files and real-full 64 files.
- **Gates**: verifier independently ran fmt/clippy/test at 14:14 on final `gui.rs` `CF0C2152…`: all exit 0, 31 test-result lines = **1367 passed / 0 failed / 0 ignored**; `xtask verify-version` PASS (3.0.1, vc77, 24 literals); `xtask check` PASS 39 suites / 1367 passed. After the 16:09 `app.js` asset-only fix and 16:44 rebuild, lead re-ran all gates at 16:45–16:46 (exit 0; logs in `docs/evidence/stage11/gates/` verified by verifier: fmt 0 B, clippy 216 B, cargo-test 95,241 B 1367 passed, xtask-check 99,476 B 39 suites/1367, verify-version 65 B, exitcodes all 0).
- **Reproducibility / dry-run**: isolated copy reproduced the APK byte-for-byte (`16E12E67…D969`) and idsig `A4418C57…`; `build exe` same code/size, differing only in 24 bytes of PE timestamp/PDB GUID (OBS-1); final `EC40D388…`/Setup not rebuilt in copy (GAP-5/UNVERIFIED-3); independent `apksigner verify --verbose`: v1/v2/v3 true, v3.1/v4 false, 1 signer, exit 0. `build all --dry-run`, `release 3.0.1 --dry-run` zero side effects; `auto-release 3.0.1 --dry-run` correctly rejected (beta-only). 4 extra `--asset` yields 6 release assets; real release facts are recorded and independently verified in §10.1 (UNVERIFIED-1 closed).
- **Code review**: build.rs (deterministic 7-step APK pipeline, miniz fixed timestamps, zipalign, apksigner sign+verify, keystore guard, JDK fallback incl. Minecraft runtime — OBS-2); release.rs (8 files/24 literals, beta warning, checksum table append, token priority, curl via stdin not argv, git push token in one-shot URL — OBS-3/4); autorel.rs (beta-only, gate order fmt→clippy→build all→cargo test→xtask check→verify products). Python dev tools removed from git; `rust.yml` has no Python steps and no JDK install (dry-run only). `构建手机端 APK.bat` is 446 B UTF-8 **without BOM** + `chcp 65001` (verified bytes/content; lead ran it via `cmd /c`); notes/README/docs corrected to 247 lines/13,916 B (8 sections, 3.0.0 history 249/14,074 B retained).
- **MINOR-1 (closed) / GAP-1 (closed)**: `sync_autostart(reason: AutostartSyncReason)` with Startup/SettingChanged/UserAutostartOn/UserAutostartOff and Owned/Foreign/Absent; `!want` deletes only Owned, keeps and logs Foreign; only explicit `UserAutostartOn` forces write (schtasks `/SC ONLOGON /RL HIGHEST`, non-elevated fallback `reg add` HKCU Run), `UserAutostartOff` deletes Owned; 9 autostart unit tests pass. Real-device `real-device/real-full/minor1/minor1.json` **22/22** covers autostart=false foreign kept, autostart=true foreign kept + “本次未写入本副本…” log, explicit on → non-elevated schtasks Access denied → fallback HKCU Run own value, explicit off → delete, cleanup clean. Historical `e2e/minor1/registry_test.json` (old exe, phase B true / phase C automation miss, harness expectation false) kept as history only.
- **Real-device multi-round (GAP-4 closed)**: `docs/evidence/stage11/real-device/real-full/summary.json` (16:32:51–16:38:55, exe `EC40D388…`) independently recomputed: **163/163 checks true, all errors null** — mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; covers mirror native-resolution full frame (bbox 0/−1 px), gestures (tap/outside tap/double-click/long-press-right-click/drag), touch off/on, auto-cast, settings pages/notifications/dialogs, restart, clean stop/exit 0. 128/130 copied `real-device` files matched probe sources by SHA256 (the other 2 were live stability files, later 16/16 matched). Known limits: first tap after re-enabling touch triggers reconnect (same as 3.0.0 classes.dex); non-elevated autostart falls back to HKCU Run; real UAC untested (GAP-2/UNVERIFIED-4).
- **40-minute GUI stability (GAP-3 closed)**: copied to `docs/evidence/stage11/real-device/stability/` (16 files 555,864 B, SHA256 16/16 match probe source); `STABILITY.md`/`stability.json`: **PASS** (17 checks all ok), started 16:44:40, window 16:44:41 (0.31 s), finished 17:24:44, actual **2403.8 s** (planned 2400 s), exe `EC40D388…`; samples 80; window_alive 80/80 (1.0); responsive 80/80; unresponsive 0; crash 0; RSS 26.44→27.19 MB, peak 27.38, mean 26.97, delta +0.75 MB; CPU mean 0.86% (total 20.42 s); threads 15→10; handles 354→349; interactions 7/7 ok (settings_open_close×2, move_window×2, minimize_restore×2, about_open_close); screenshots 8/8 nonblank (min stddev 20.35); WM_CLOSE exit 0 / 0.2 s; no leftover processes; 0 `[ERR]` log lines. Scope: no-phone real-window GUI/WebView2 stability with light interactions (real-device streaming stability is separate, see real-full).
- **Findings status**: BLOCKER 0, MAJOR 0, no open BLOCKER/MAJOR. **Closed**: MINOR-1 (autostart ownership), MINOR-2 (notes license numbers/bat encoding), MINOR-3 (final artifacts/evidence sync), MINOR-4 (docs diff/test counts), MINOR-5 (final docs/dist reports + index/ZIP refreshed at 17:48, independently verified 220/220 payload + MANIFEST), MINOR-6 (post-release CI failure in `set_version_same_version_does_not_bump_code_or_rewrite` due to CRLF loss in `rewrite_version_rs` at release.rs:589; fixed by `a7e9d90` with CRLF regression test, CI run 50474774336 success, local 1368 passed), GAP-1 (real-UI autostart toggle), GAP-3 (40-min GUI stability), GAP-4 (real-device multi-round archived), OBS-7 (worktree committed as `0278e50`), UNVERIFIED-1 (release 488964569, tag v3.0.1, 6 assets sizes/SHA256, latest, checksum table, CI verified via API), UNVERIFIED-2 (bat UTF-8 no-BOM + chcp 65001 confirmed; lead `cmd /c` test). **Partially closed**: UNVERIFIED-4 (GitHub Actions CI now verified: release commit run failure → fix run success; real UAC still unverified). **Open**: GAP-2 (real UAC install/upgrade/uninstall), GAP-5 (final exe/Setup not independently rebuilt in copy), UNVERIFIED-3 (same; post-16:09 gates re-run by lead, verifier checked logs). OBS-1..11 unchanged (OBS-1 24-byte PE metadata; OBS-2 Minecraft JDK fallback; OBS-3 push token in argv; OBS-4 push before API; OBS-5 ignored leftovers; OBS-6 checksum heading detection; OBS-7 closed; OBS-8 adb daemon permission race; OBS-9 old-exe first-round config; OBS-10 stability start 16:44:40 authoritative; OBS-11 first notes refresh stale facts fixed).
- **Release facts (§10.1, verified via GitHub API 18:00–18:18)**: release id 488964569 at https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.1 (published 2026-12-19T09:52:04Z; draft=false, prerelease=false, latest=v3.0.1; body 27,069 chars with `### 校验` table matching). Annotated tag object `7102ef1b…` → commit `0278e50e324c81adb9caa6612dc0354e50f68b56`. Six assets (API size/sha256 = local): Setup 28,167,575 B `813D3ED0…8F41`; APK 157,987 B `16E12E67…D969`; dx-app 4,889,600 B `EC40D388…E19D`; zh report 88,636 B `C58E1851…0F8392`; en report 110,527 B `DE561974…830C0`; ZIP 21,217,298 B `2633D09E…EB6DE`. CI: release commit run 50472960871 **failure** (only `set_version_same_version_does_not_bump_code_or_rewrite`, xtask 85/1, CRLF loss in rewrite_version_rs); fix `a7e9d90` run 50474774336 **success**; verifier independently reproduced the CRLF no-op mechanism and re-ran `cargo test -p xtask --offline` exit 0. Tag remains on `0278e50`; fix changes no product artifact. Section 10.1 post-release appendix is written to docs only (sealed ZIP keeps the 17:34 report and its checksums). Open boundaries: GAP-2/UNVERIFIED-4 (real UAC), GAP-5/UNVERIFIED-3 (independent rebuild of final Setup/exe).
