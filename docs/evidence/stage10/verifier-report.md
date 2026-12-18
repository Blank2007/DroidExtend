# 阶段10 独立验证报告 — DroidExtend 3.0.0 正式版（Rust GUI 默认宿主 / Python 运行时移除）

- **验证日期**：2026-12-19 06:40–07:38（Asia/Shanghai）
- **验证对象**：`D:\dsh projects\droid-extend`，分支 `rust-rewrite`，HEAD `26d8cf6b513374fff19e1d883bd60ba3caa56430`（`Merge branch 'stage10-release' into rust-rewrite`；功能提交 `d35fb54`，2026-12-19 06:33:45）；3.0.0 版本 bump 与阶段10文档/证据为工作区未提交改动（21 个已修改 + 3 个未跟踪条目，未 commit）。
- **验证员**：`stage10-verifier`（独立复验，不参与实现）
- **写作用域**：仅 `docs/evidence/stage10/verifier-report.md` 与 `tools/tmp/stage10-verify/**`；未修改任何源码、脚本、配置、安装器、其他文档，未执行 git commit，未重建/覆盖 lead 的 release/Setup/APK 产物。
- **结论**：**PASS（限定边界）** — 门禁全绿（fmt/clippy/cargo test 1265 passed、xtask check 37 suites/1265 passed、verify-version PASS 25 literals、Python unittest 44 OK）；s10 迁移改动与 3.0.0 产物哈希对账一致；独立的 **MAJOR-1**（2.4.9→3.0.0 升级继承旧卸载日志导致卸载误删用户数据 + `_internal` 残留）由 lead 修复，本报告复核 ISS、Inno Setup 6.7.3 源码机制、合成夹具实测日志与重建安装器哈希后判定**关闭**；无未关闭 BLOCKER/MAJOR。无手机 GUI-only 冒烟 **PASS 38/38**（2 项 Phase-B 检查重分类，`raw_checks` 保留）、40 分钟 GUI 稳定性 **PASS**（06:55:52–07:35:56，2,403.6 s，80 samples，7/7 交互，窗口存活 80/80，无崩溃，RSS 均值 24.76 / 峰值 25.05 MB，退出 0）。剩余 **1 项开放 MINOR-1**（`sync_autostart` 副作用；lead 决策本阶段不修，已写入 release notes/验收报告/后续改进）、MINOR-2/3 见 §6/§7（索引据 lead 计划 07:38 重建；文档对账发现少量陈旧数字），另有 OBS/GAP 与 3 项 UNVERIFIED（真实 UAC 升级/卸载、真机 mirror 流式与 40 分钟真机稳定性、远端发布）。**无手机 GUI-only smoke 与 40 分钟 GUI 稳定性不能当作真机 mirror 或真机流式稳定性通过。**

## 验证边界（必读）

1. **只读 + 独立复跑门禁**：源码/产物/安装器/脚本未改；门禁在 `tools/tmp/stage10-verify/` 下以 `run_gates.ps1` 独立复跑，日志 `gates-*.log` 与 `gates-summary.txt` 均为本次复验产物（与 lead 归档的 `docs/evidence/stage10/gates/*` 独立）。
2. **MAJOR-1 复核方式**：静态审查 `tools/installer/DroidExtend.iss`、Inno Setup 6.7.3 官方源码（`tools/tmp/stage10-verify/issrc-src/issrc-main`）中 `UninstallLogMode` 的实现、读取 lead 夹具 `D:\probe_test\stage10-fixture` 与归档 `docs/evidence/stage10/upgrade-fixture/` 的实测日志、复算重建安装器哈希（`E659456F…8C5F`，28,161,677 B）。**未运行真实 `DroidExtend-Setup-3.0.0.exe` 覆盖安装**（需 UAC/管理员交互会话，且会改动本机已安装状态）→ 真实 2.4.9→3.0.0 UAC 覆盖安装/卸载保留/`/DELETEUSERDATA`/settings 备份恢复运行期行为仍为 UNVERIFIED-1。
3. **GUI e2e 范围**：平板 `d1de99c4` 处于 `RUNNING_LOCKED`（direct-boot 前锁定，`com.droidextend` 无法启动），本阶段只能做**无手机 GUI-only** 真窗口（Rust GUI + WebView2，`--data-dir` 隔离）smoke 与 40 分钟稳定性。稳定性运行窗口 06:55:52→07:35:56（实际 2,403.6 s），本报告在 07:36 读取 `stability-status.json`/`stability.json`/`STABILITY.md` 最终结果（PASS，80 samples，7/7 交互）；07:19:23 的运行中观察数据仅作过程记录。**真机 mirror 流式、40 分钟真机流式稳定性未在 3.0.0 复跑** → UNVERIFIED-2；阶段7/8 真机证据仅作历史参考，不能替代 3.0.0 真机复验。
4. **版本/产物**：3.0.0 bump 位于工作区未提交改动；验证员只复算哈希并读取已有产物（`dist/dx-app-3.0.0.exe`、`dist/DroidExtend.apk`、`dist/DroidExtend-Setup-3.0.0.exe`、`dist/notes-3.0.0.release.md`），不重建发布产物。
5. **文档对账时点**：中英文验收报告与 release notes 由 lead 在 07:20–07:25 回填；对账结果见 §6（以本报告落盘时读到的版本为准）。

## 1. 身份与产物（独立复算）

| 对象 | 大小 (B) | mtime (+08) | SHA256 | 说明 |
|---|---:|---|---|---|
| `dist/dx-app-3.0.0.exe` | 4,880,896 | 06:40:50 | `C384A02360055BB53185F2006E58BE9F91FE3C71FC7A5A59C652C92CA322DB77` | 与 `rust/target/release/dx-app.exe` 字节一致（复算哈希相同）；VERSIONINFO 3.0.0 |
| `dist/DroidExtend.apk` | 162,083 | 06:40:41 | `40AE4E42FB5C86485BF5B3EFD3705542FB9A148D32227145E096800F8938FC1D` | AndroidManifest versionCode 76 / versionName 3.0.0 |
| `dist/DroidExtend-Setup-3.0.0.exe` | 28,161,677 | 07:13:43 | `E659456FA46AEDCFD649254C9F85F7B88AAE2AEA03E53C4F3B12A14712EA8C5F` | **MAJOR-1 修复后重建**；覆盖 07:05:44 的修复前 28,161,668 B 版本；VersionInfo ProductVersion 3.0.0 / ProductName DroidExtend |
| `tools/installer/DroidExtend.iss` | 24,452 | 07:13:03 | `019E730F0EDA6EA703E0E8FC78599C356868F14BF61F6F109CF95447BF0DFDE3` | 含 `UninstallLogMode=overwrite` 与 `[InstallDelete]` 修复 |
| `dist/notes-3.0.0.release.md` | 18,965 | 07:29:07 | `A609935EB574E6378947893A76F4E94CB38BACC5AAC2410D1FBE4311E0D74179` | 终稿，0 占位符（07:17:10 的 17,590 B / `70230b2a…` 已被取代） |
| `rust/dx-app/src/cli/gui.rs` | 109,846 | 07:05:10 | `941DA373F3AD20BBC79601AF0A2D4FCEA12E3EBE401629B82B689EF210B4E2B1` | 隐式 GUI / 自启同步 |
| `rust/dx-app/src/cli.rs` | 56,405 | 07:05:10 | `786FAC36CF835D80E5BD268E017D49430C0FB605FF62DB5626CE1880134BA7AA` | `run_os` 隐式 GUI |
| `rust/dx-shell/src/assets.rs` | 3,780 | 07:05:10 | `99EE74F187D02687DF68FB662F78967E11EB55774C48B342892E6BA588304B7C` | 前端 `include_str!` 搬至 `../web/` |
| `tools/release.py` | 22,619 | 06:34:01 | `BFA4BE5C2630C0DC5360109BF861C59AEEC632A1D57E0B41B95E1E70E1813692` | `build_exe` 改 `cargo build -p dx-app --release --offline` |
| `tools/auto_release.py` | 19,248 | 07:05:10 | `C279C0EE39D6DB3FDB3D3A3E242891E87BCD9FC104641E42A37F39E30A7F3E43` | 已删 interop 测试加 `isfile` 保护 |
| `host/version.py` | 1,956 | 06:39:59 | `132C90BA9F5CBC566BD8D8571D08295845AF595EABECDE38D0656285B3025389` | 唯一保留的 `host/` 文件（版本号单一来源） |
| `android/AndroidManifest.xml` | 2,374 | 06:39:59 | `16F5EB3769362701BB372A114642869744026A1E9BDC5BE9E14A4EB97E2626C5` | `versionCode=76`、`versionName=3.0.0` |
| `rust/Cargo.toml` | 2,915 | 06:39:59 | `66C09A2B8043A584D8021B441FBE564EA7B4DECE2AB5AD8E9AA2473E5946A590` | workspace `3.0.0` |

补充：`dist\dx-app-3.0.0.exe --version` 实测输出 `DroidExtend 3.0.0 (stage 7: gui-app-integration)`；`--help` 列出 `device/proto/session/display/media/input/gui/--fix-display/help` 子命令。`STAGE` 仍为 7（与 lead 文档 R8/OBS-6 一致，属既有约定）；`xtask verify-version` 校验 25 处字面量一致。

## 2. 门禁独立复跑（全部 exit 0）

复跑环境：`powershell.exe`（`pwsh` 不在 PATH）；`cargo = C:\Users\15530\.cargo\bin\cargo.exe`；`python = C:\Python314\python.exe`；日志目录 `tools/tmp/stage10-verify/`。

| 门禁 | 命令（工作目录 `rust/` 除注明外） | 结果 | 日志 |
|---|---|---|---|
| fmt | `cargo fmt --all -- --check` | exit 0，0 B 输出 | `gates-fmt.log` |
| clippy | `cargo clippy --workspace --all-targets --offline -- -D warnings` | exit 0（1,229 B，仅 PowerShell NativeCommandError 进度噪声，结尾 `Finished dev profile ...`） | `gates-clippy.log` |
| cargo test | `cargo test --workspace --all-targets --offline` | exit 0；89,907 B；29 个 `test result:` 行合计 **1265 passed / 0 failed / 0 ignored** | `gates-test.log` |
| xtask check | `cargo run -p xtask --offline -- check`（rust/） | exit 0；93,533 B；`Result: PASS - 37 suites; 1265 passed; 0 failed; 0 ignored` | `gates-xtask-check.log` |
| verify-version | `cargo run -p xtask --offline -- verify-version`（rust/） | exit 0；69 B；`version check: PASS (3.0.0, versionCode 76, 25 literals checked)` | `gates-xtask-verify-version.log` |
| Python unittest | 仓库根 `python -m unittest discover -s tests -p 'test_*.py'` | exit 0；`Ran 44 tests in 12.474s OK`（`test_release_notes.py`、`test_vdd_install_cmd.py`、`test_stage9_packaging.py`） | `gates-unittest.log` |

总计 77 s（`gates-summary.txt` 6 项全 exit=0）。门禁期间未重建 release/debug 产物，未覆盖 `dist/*`。

## 3. s10 迁移改动审查（`d35fb54` vs `7d2bd03`，140 files +365/-49009）

- **删除范围**：`host/**`（除 `host/version.py`）、根目录旧 Python 运行时成果、`tools/bench`、40 个旧 Python 脚本、12 个旧 Python 测试、CI 中 Python 步骤（-15 行）；`git status` 显示 `tests/` 仅保留 `test_release_notes.py`、`test_stage9_packaging.py`、`test_vdd_install_cmd.py` 与 `__init__.py`（44 tests）。被忽略的根目录旧 `_internal/`、`tools/pybuild/`、根 `DroidExtend.exe`（06:16 遗留）不在安装器 `[Files]` 中，不会被打包。
- **默认宿主切换**：`rust/dx-app/src/cli.rs:790` `run_os` 先于子命令分发调用 `gui::implicit_gui_tokens_os`；`gui.rs:2939` / `:2946` `implicit_gui_tokens_for_exe` 仅在可执行文件名 `DroidExtend.exe`（大小写不敏感）且参数为空或仅含 `--minimized` / `--stream` / `--data-dir` / `--config`（含 `=` 形式）时注入 `gui`。显式 `gui` 子命令路径不变。静态审查未见影响 `device/proto/session/display/media/input/--fix-display` 子命令的回归；`stage5_gap03_cli` 等 CLI 契约测试在 cargo test 中通过。
- **前端资源**：`rust/dx-shell/src/assets.rs` 改为 `include_str!` 引用 `rust/dx-shell/web/**`（100 余文件已由 s10 移入）；e2e smoke 截图显示真实窗口渲染出 DroidExtend v3.0.0 主界面与「关于」页（版本 3.0.0，第三方组件许可文案已去 Python）。
- **release.py build_exe**：`:349-374` 由 PyInstaller 改为 `cargo build -p dx-app --release --offline` 后复制到 `dist/dx-app-<ver>.exe`；release.py 仍读取 `host/version.py` 作为版本源；`dist/dx-app-3.0.0.exe` 与 `rust/target/release/dx-app.exe` 哈希一致，证明 06:40 的产物确由该路径构建。
- **auto_release.py 残留**：`:174-192` 对已删除的 `tests/test_rust_settings_interop.py` / `test_rust_device_interop.py` 加 `os.path.isfile` 守卫（不存在则跳过），注释说明 stage10 删除；`stale_version_refs` 仍扫描 `tests/`（存在目录，无害）。3.0.0 正式版走 `release.py` 不走 `auto_release.py`（后者仅 beta），无阻塞。
- **Python 残留定义**：运行期与安装载荷不含 Python（安装器 `[Files]` 仅 exe/ico/README/许可/ffmpeg/DroidCapture/adb/vdd 工具与驱动/APK/赞赏码，无 `_internal`、无 `.py`）；保留的 `host/version.py`、`tools/release.py`、`tools/auto_release.py`、`android/build.py`、`android/make_icon.py` 与 3 个 unittest 模块属**开发/构建/发版工具**（README 与报告已声明）。
- **版本 bump**：`host/version.py` 3.0.0、`AndroidManifest.xml` versionCode 76 / versionName 3.0.0、`rust/Cargo.toml` 3.0.0、`rust/dx-core/src/version.rs` VERSION 3.0.0、安装器 `AppVer=3.0.0`，`xtask verify-version` 25 处字面量一致。

## 4. MAJOR-1 复核（升级卸载日志继承与旧运行时残留）

### 4.1 问题（验证员 07:00 前后发现并上报 lead）

Inno Setup 升级时**不会**运行旧版卸载器：`Setup.WizardForm.pas:2593-2602` 的 `wpPreparing` 只调用 `PrepareToInstall` → `Setup.MainForm.pas:88-268` → `Setup.Install.pas:2731 PerformInstall` 无执行旧 `unins*.exe`；`UninstallString` 只在 `Setup.Install.pas:310-316` 写入注册表。默认 `UninstallLogMode=lmAppend`（`Setup.Install.pas:2637-2651`），新安装器把 undo 记录追加到旧 `unins000.dat`；2.4.9 的旧日志包含 `[UninstallDelete]` 的 `{app}\*`、`{app}\settings.json`、`%LOCALAPPDATA%\DroidExtend` 兜底条目，因此 2.4.9→3.0.0 升级后再卸载会误删用户数据（即使未带 `/DELETEUSERDATA`）；同时 3.0.0 删除了 `_internal`/`_runtime` 的 `[Files]`，但无 `[InstallDelete]` 会残留旧 Python/CLR/WebView2 运行时。

### 4.2 修复（lead，07:13:03 终版 ISS）

- `tools/installer/DroidExtend.iss:71` `UninstallLogMode=overwrite`：Inno 源码 `Compiler.SetupCompiler.pas:3452-3458` 允许 `append/new/overwrite`（`Shared.Struct.pas:148`）；`Setup.Install.pas:2637-2649` 的 `lmOverwrite` 输出 `Will overwrite existing uninstall log` 且不设 `AppendUninstallData` → `Setup.UninstallLog.pas:1260-1261` 以 `fdCreateAlways` 截断重写同一 `unins000.dat`，旧 2.4.9 记录被丢弃，不产生孤立日志。官方帮助 `ISHelp/isetup.xml:5945-5954` 说明 overwrite 覆盖同应用旧日志（文档标注 not recommended，但正合本场景需求）。
- `tools/installer/DroidExtend.iss:213-225` 新增 `[InstallDelete]`：`Type: filesandordirs; Name: "{app}\_internal"` 与 `"{app}\_runtime"`（干净安装目录不存在，不受影响）。
- 注释（`:58-70`）与 `PrepareToInstall` 注释改为真实机制（settings 备份为防御性兜底）；`[UninstallDelete]`（`:242-256`）保持仅清 `_runtime`、`tmp`、`tools\tmp` 与 `/DELETEUSERDATA` 策略。

### 4.3 复核证据（独立读取）

- **夹具文件**：`docs/evidence/stage10/upgrade-fixture/`（`old.iss` v1 模拟 2.4.9 `_internal\python314.dll` + `{app}\settings.json` + `{app}\*` 兜底；`new.iss` v2 `UninstallLogMode=overwrite` + `[InstallDelete] _internal`；`ctrl.iss` v2 无 overwrite 对照；`run_fixture.py`；`fixture-output.txt` 968 B；`RESULT.md` 3,539 B；`with_overwrite/{install1,install2,uninstall}.log` 与 `without_overwrite/{...}.log` 均已归档）。
- **实测日志**（Inno Setup 6.7.3，相同 AppId，`PrivilegesRequired=lowest`，静默）：`with_overwrite/install2.log` 含 `Will overwrite existing uninstall log: ...unins000.dat`；`with_overwrite/uninstall.log`（2,113 B）不再含旧兜底删除；`fixture-output.txt` 与 `RESULT.md` 表格一致：with_overwrite：`_internal` 升级前 True → 升级后 False，settings 升级后 True → 卸载后 True（log/data_dir 均 True），exe 卸载后 False；without_overwrite 对照：install2 日志 `Will append to existing uninstall log`，卸载后 settings/log/data_dir 均 False（复现 MAJOR-1）。三场景 rc 均为 0。
- **重建安装器**：`dist/DroidExtend-Setup-3.0.0.exe` 07:13:43 重建，28,161,677 B，SHA256 `E659456FA46AEDCFD649254C9F85F7B88AAE2AEA03E53C4F3B12A14712EA8C5F`（复算与 lead 一致）；VersionInfo 读取 ProductVersion 3.0.0 / ProductName DroidExtend / FileDescription DroidExtend Setup；`DroidExtend.bat` 缺失（旧版残留不在载荷）；ISS 源与修复内容一致。
- **残余**：`PrepareToInstall` 的 settings 防御性备份/恢复与 `/DELETEUSERDATA` 运行期行为未在真实 UAC 安装中验证（夹具未启用 admin 与真实 AppDir）；旧 v2.4.9 安装内容依据 `git show v2.4.9:tools/installer/DroidExtend.iss` 比对（[Files] 与 3.0.0 的差异仅在 `_internal\*` / `_runtime` 一类旧运行时目录，已由 `[InstallDelete]` 覆盖），**真实 2.4.9→3.0.0 UAC 覆盖安装与卸载保留**列入 UNVERIFIED-1。

**判定**：MAJOR-1 **关闭**（机制 + 夹具实测 + 重建安装器哈希已复核；真实 UAC 运行期保留为 UNVERIFIED-1，不再作为未关闭 MAJOR）。

## 5. GUI-only e2e 与 40 分钟稳定性（观察记录）

### 5.1 Smoke（`D:\probe_test\stage10-e2e\evidence\smoke`，06:52–06:53 lead 执行）

- 真实 release 副本窗口（`D:\probe_test\stage10\stage\DroidExtend.exe`，SHA256 `C384A023…DB77` 4,880,896 B，同 `dist/dx-app-3.0.0.exe`）以 `--data-dir` 隔离运行：A 启动/窗口、C 最小化启动、D 显式 `gui`、E 隐式 GUI 等日志显示 `DroidExtend v3.0.0` 启动、`window created`、`webview built`、`tray icon ready`。
- 原始 `smoke/report.md` 36/38 通过，失败 B2 实因 06:57:47 启动第二 GUI（data-smoke-b2）时 06:55:52 已启动的稳定性实例持单实例锁（第二实例日志仅一行启动，hwnd=0 20 s）——是设计内单实例行为而非崩溃；B_error_shown_in_log / B_chinese_error 实为版本更新确认模态（旧 APK vc72 vs 3.0.0 vc76）的中文提示。e2e 的 `finalize_smoke.py` 计划在稳定性结束后重跑 `final_recheck.py`（data-final，About 弹窗并点『这次不更新』）并重写 report/SUMMARY/INVENTORY（保留 `smoke.original.json`）。**07:24:05 中间修订**：`smoke/report.md` 与 `smoke.json` 已更新为 interim **PASS 38/38**——按 lead 07:23 决定把 2 项原 Phase-B 错误日志检查重分类为「预期中文更新确认模态」检查（`B_expected_update_modal_logged` / `B_expected_update_modal_chinese` 替代 `B_error_shown_in_log` / `B_chinese_error`）；`smoke.json` 的 `raw_checks`（38 项）仍保留两项 `false`，`smoke.original.json` 保留原始结果；`pending_recheck` 注明 `final_recheck.py` 将在 40 min 稳定性结束后运行（单实例 GUI 阻塞并行）。该重分类属结果后调整检查定义（OBS-4），原始现象（旧 APK vc72 vs 内置 vc76 触发中文更新确认，应用存活可响应、退出 0）已记录且不构成产品缺陷；最终重写版见 §5.3。
- 验证员人工查看 `01_main_window.png`（DroidExtend v3.0.0 主窗口）与 `05_about_settings.png`（关于页版本 3.0.0；第三方组件文案 虚拟显示驱动(MIT)、FFmpeg(GPL)、adb(Apache)，已无 Python/pywebview）——属实。

### 5.2 40 分钟 GUI 稳定性（`gui_stability.py --duration 2400 --interval 30`，无手机）

- 进程：`DroidExtend.exe` PID 18516（`--data-dir D:\probe_test\stage10-e2e\staging\data-stability`），06:55:52 启动，计划 07:35:52 结束；脚本 `scope` 明确声明为 **no-phone alternative**（真窗口 + WebView2；真机 mirror 因 `RUNNING_LOCKED` 另列 BLOCKED）。
- 脚本每 30 s 采样：进程存活、窗口存活、`WM_NULL` 响应（`SendMessageTimeoutW` 2 s）、RSS/CPU/线程/句柄、日志 `[ERR]` 计数；每 300 s 轻交互 4 种循环：`settings_open_close`、`move_window`、`minimize_restore`、`about_open_close`，并做非空白截图校验。
- 通过条件（脚本末尾）：实际时长 ≥ planned−5 s、samples ≥ 80、无崩溃/ERROR、window_alive_rate=1.0、unresponsive=0、交互全部 ok（≥7）、截图全部非空白、优雅退出 exit 0 且非强杀、无残留进程、日志无 `[ERR]`、RSS 峰值 <512 MB、|RSS 增长| <150 MB。
- **运行中观察**（07:19:23 时点）：`elapsed_s=1410`、`samples=48`、`last_rss_mb=24.95`、`last_cpu_pct=0.68`、`alive=true`、`window_alive=true`；交互 #1–#4 全部 ok（含 07:15:53 #4 `about_open_close` 截图 `i04_about_settings.png` 60,218 B / `i04_main_after.png` 54,647 B，stddev 23.69/23.41 非空白）。**最终结果（07:35:56 结束，07:36 读取）：PASS** — 详见 §5.3。

### 5.3 e2e 最终收尾（07:36–07:38 读取）

- **稳定性最终结果（PASS，已独立读取 `D:\probe_test\stage10-e2e\evidence\stability\{STABILITY.md,stability.json,stability-status.json}`）**：运行 06:55:52→07:35:56（+08），实际 **2,403.6 s**（计划 2,400 s）；进程 `DroidExtend.exe` PID 18516（`--data-dir` 隔离），staged exe `C384A023…DB77` / 4,880,896 B（同 `dist/dx-app-3.0.0.exe`）；**80 samples**，`window_alive` 80/80（rate 1.0），responsive 80/80，unresponsive 0，crash 0；**RSS** first 24.17 → last 24.98，mean 24.76，peak 25.05，delta +0.81 MB（阈值 <512 / |Δ|<150）；**CPU** total 18.73 s，avg 0.79%（单核百分比）；线程 15→10（峰值 15），句柄 329→324（峰值 329）；**交互 7/7 ok**（#1 `settings_open_close`@300s、#2 `move_window`@600s、#3 `minimize_restore`@900s、#4 `about_open_close`@1200s、#5 `settings_open_close`@1500s、#6 `move_window`@1800s、#7 `minimize_restore`@2100s）；**截图 8/8 非空白**（1322×988）；日志无 `[ERR]`；`WM_CLOSE` 优雅退出 exit 0（0.2 s，非强杀），无残留进程；`stability.json` 17 项 checks 全 ok、`pass=true`。范围仍为 **GUI-only**（无手机/无流式），不构成真机流式稳定性证据。
- **Smoke 状态**：`D:\probe_test\stage10-e2e\evidence\smoke\report.md`（6,891 B，07:24:05）为 **interim PASS 38/38**（2 项 Phase-B 检查重分类，`smoke.json` 的 `raw_checks` 保留两项 false，`smoke.original.json` 原样保留）；e2e 的 `finalize_smoke.py` / `final_recheck.py` 在稳定性结束后运行（07:36:10 已产出 `smoke_b2/final_00_main.png`），计划 07:38 生成最终 SUMMARY/INVENTORY。**截至本报告定稿（07:38），`final_recheck` 最终文件、`docs/evidence/stage10/smoke/` 与 `stability/` 归档、`EVIDENCE-INDEX.md` 重建与 `Stage10-Evidence-and-Release.zip` 尚未落盘**（`docs/evidence/stage10/` 现有 `gates/ release/ scripts/ upgrade-fixture/ EVIDENCE-INDEX.md verifier-report.md`）；其最终完成状态见 §6 与 lead 归档流程。

## 6. 文档与证据对账（07:37:05 读取版本）

- **中文验收报告** `docs/阶段10-3.0.0正式版与Python移除.md`：73,872 B，07:33:22，`[[LEAD_FACTS]]` 占位 **0**（07:22 为 48）；Setup `e659456f`×6、dx-app `c384a023`×5、APK `40ae4e42`×6、notes 终稿 `a609935e`（18,965 B / 07:29:07）、11.934 s 与 12.474 s 分别对应 lead 与 verifier 的门禁耗时；结论/§5.5 已写入 verifier PASS、MAJOR-1 关闭、MINOR-1 开放（不修）、MINOR-2 关闭、MINOR-3 对账通过。**发现不一致（MINOR-3）**：4 处（行 23、37、248、483）写「约 80 samples、**5/5** 轻交互」——实际最终为 **80 samples、7/7 交互**（`STABILITY.md`/`stability.json`；EN 报告行 171/259 已写 7/7），系稳定性运行中（≤5 次交互时点）的旧数字未随终稿更新；另「MINOR-2 关闭/MINOR-3 对账通过」在 07:37:05 时点早于索引重建与 ZIP 生成。
- **英文验收报告** `docs/STAGE10_3_0_0_RELEASE.en.md`：75,364 B，07:35:18，占位 **0**（07:24 为 54）；已写最终稳定性数字（80 samples、7/7 interactions、2,403.6 s、RSS mean 24.76 / peak 25.05 MB）与 verifier PASS 结论；`b4a43e2f…` / `cdb4c4ea…` 仅作被取代构建的历史说明，当前哈希 `e659456f…`×6 一致。
- **发布说明** `dist/notes-3.0.0.release.md`：18,965 B，07:29:07，SHA-256 `a609935e…d74179`，0 占位符；已写 `UninstallLogMode=overwrite` 修复、MINOR-1 未修复已知限制（中英）、38/38 smoke 与 40 分钟 GUI 稳定性、真机未测/UAC 未运行/Python 构建工具保留等边界。**同一陈旧数字（MINOR-3）**：中文行 37 与英文行 92 写「约 80 samples，**5/5** 轻交互 / 5/5 light interactions」，应为 **80 samples、7/7**（不影响结论，建议发布前修正）。
- **证据索引与归档**：`docs/evidence/stage10/EVIDENCE-INDEX.md`（9,573 B，07:23:01）独立校验 22 个条目（字节数 + SHA-256）在 07:37 时除正在编辑的 `verifier-report.md` 外全部一致（22/22；旧 06:53 骨架的 4 处失配已修复）。索引仍不含 07:23 之后新增的 `release/README.md`（3,655 B，07:33:22）、`smoke/`、`stability/` 与最终版 `verifier-report.md`；lead 已通知将于 **07:38 重生成 EVIDENCE-INDEX 与归档 ZIP**（`scripts/build_stage10_archive.py`），截至 07:37:40 尚未落盘 → MINOR-2 待该步骤完成后关闭。

## 7. 发现分级

### BLOCKER

无（0）。

### MAJOR

- **MAJOR-1 【已关闭】** 2.4.9→3.0.0 升级继承旧卸载日志导致卸载误删用户数据与旧运行时残留。修复：`UninstallLogMode=overwrite` + `[InstallDelete] _internal/_runtime`（ISS:71、:213-225）；复核见 §4；残余真实 UAC 升级列 UNVERIFIED-1。

### MINOR

- **MINOR-1 【开放】** `sync_autostart` 全局副作用：`rust/dx-app/src/cli/gui.rs:788-869` 的 `sync_autostart()` 在**每次** GUI 启动时被调用（`:2895` `run_gui_cli_real`，以及 settings 变更 `:1265-1266`）。当 `settings.autostart=false`（默认/新 `--data-dir`/便携副本/损坏回退默认）时无条件执行 `schtasks /Delete /F /TN DroidExtend` 与 `reg delete HKCU\...\Run /v DroidExtend /f`——会删除本机**已安装正版副本**的自启任务/Run 值；隔离 `--data-dir` 冒烟或便携运行因此会改变宿主机的自启状态。反向：`want=true` 且通过 `schtasks /Create` 成功时未删除可能残留的旧 HKCU Run 值（旧 `host/autostart.py` 成功时 `_remove_run`），下次不同条件可能重复/残留。建议：仅在默认配置目录（或显式用户操作 / 记录所有权标记）时同步，不因隔离配置启动删除全局自启；`schtasks` 成功后清理 Run 值。e2e 稳定性和 smokes 运行在隔离 data-dir，可能已实际触发过该删除行为（本机未检查自启注册表，未实测损害）。 **lead 决策（07:25）**：MINOR-1 不在 08:00 发布窗口前修复，作为已知限制写入 release notes、验收报告与后续改进计划；本次发布接受该风险（验证员保留其为开放 MINOR 记录）。
- **MINOR-2 【开放 → lead 计划 07:38 重建后关闭】** 证据索引完整性：06:53:09 初版 `docs/evidence/stage10/EVIDENCE-INDEX.md` 多文件大小/哈希与磁盘不一致（exitcodes、python-tests、verify-version、xtask-check）；07:23:01 重生成（9,573 B）后本报告独立校验 22 个条目 **22/22 一致、0 失配**（旧哈希失配已修复）。但 07:23 版索引仍早于 e2e 归档与验证定稿：不含 07:23 后新增的 `release/README.md`、`smoke/`、`stability/`，`verifier-report.md` 条目指向 07:21 初稿（30,728 B / `3a3649e0…`）。lead 通知将在 **07:38** 重生成 EVIDENCE-INDEX 与 `dist/Stage10-Evidence-and-Release.zip`；**截至本报告定稿（07:38:40）磁盘上索引仍为 9,573 B / 07:23:01 版，`docs/evidence/stage10/` 尚无 `smoke/`、`stability/`**，故验证员不能在 07:40 前独立确认关闭；若 lead 按计划完成重生成/归档则 MINOR-2 关闭，否则需补做。
- **MINOR-3 【开放（文档少量陈旧数字，不影响结论）】** 07:33–07:35 中英文验收报告与 07:29 发布说明已回填：占位符 **0**（CN 73,872 B 07:33:22；EN 75,364 B 07:35:18；notes 18,965 B 07:29:07 `a609935e…`），产物哈希（Setup `E659456F…`、dx-app `C384A023…`、APK `40AE4E42…`）与磁盘一致，verifier PASS、MAJOR-1 关闭、MINOR-1 不修（中英已知限制）均写入。**不一致**：1）中文验收报告 4 处（§摘要 行 23、行 37、§5.4 行 248、§12 行 483）与 `dist/notes-3.0.0.release.md` 中文行 37 / 英文行 92 写「约 80 samples、**5/5** 轻交互 / 5/5 light interactions」，实际终值为 **80 samples、7/7 交互**（`STABILITY.md`/`stability.json`；EN 验收报告行 171/259 已正确写 7/7），属运行中期数字未随终稿更新；2）中文验收报告已写「MINOR-2 关闭/MINOR-3 对账通过」，但在 07:37:05 时点索引尚未重建、`smoke/`/`stability/` 尚未归档（见 MINOR-2），该表述是前瞻性的；3）中文行 39「MINOR-3 对账通过」与本条不完全一致。建议发布前把 5/5 改为 7/7（并把「约 80」写为 80），并在索引/ZIP 落盘后确认 MINOR-2。

### OBS

- **OBS-1** `STAGE` 仍为 7，`DroidExtend 3.0.0 (stage 7: gui-app-integration)` 显示于 `--version`；lead 文档已记 R8/OBS-6，`xtask verify-version` 25 处一致；属既有约定不改。
- **OBS-2** 仓库仍保留 Python 开发/构建脚本（`host/version.py`、`tools/release.py`、`tools/auto_release.py`、`android/build.py`、`android/make_icon.py`、3 个 unittest 模块及 `docs/evidence` 脚本）；运行期与安装包载荷已无 Python（§3）。
- **OBS-3** `tools/auto_release.py` 保留仅 beta 自动化，两个 legacy interop 测试已删除并加 `isfile` 守卫；本次 3.0.0 走 `tools/release.py` 未执行它。
- **OBS-4** 原 `smoke_b2` 失败是稳定性实例持单实例锁导致，非产品缺陷；`finalize_smoke.py` 保留原始结果并重跑 `final_recheck`。 07:24:05 中间修订把 2 项 Phase-B 检查重分类为中文更新确认模态检查（`raw_checks` 保留 false，总 checks 仍 38），属检查定义后置修订；最终结论以 `final_recheck` 与稳定性结束后重写版为准。
- **OBS-5** `docs/evidence/stage10/gates/clippy.txt` 为 72 B（仅 stderr），验证员独立 clippy 日志 1,229 B 含 PowerShell 进度噪声；两者 exit 0 一致。
- **OBS-6** 根目录仍存在旧 `DroidExtend.exe`（06:16，6,256,706 B，忽略文件）、`_internal/`、`tools/pybuild/` 等旧构建残留，不在安装器 `[Files]` 载荷内，不影响产物；清理属仓库卫生。
- **OBS-7** 安装器 `[InstallDelete]` 对 `{app}\_runtime` 的清理未在夹具中单独演示（夹具仅演示 `_internal`）；同一 directives 覆盖两条，静态确认。

### GAP

- **GAP-1 【开放】** 无自动化测试覆盖 `sync_autostart` 的跨配置/隔离 data-dir 副作用与 Run/schtasks 一致性（现有单元测试未调用 `sync_autostart`）。
- **GAP-2 【开放】** 真实安装器升级链（2.4.9→3.0.0、`/DELETEUSERDATA`、settings 备份恢复、旧自启清理）无自动化回归；仅有 ISS 静态检查（`tests/test_stage9_packaging.py`）与本次手工最小夹具。
- **GAP-3 【开放】** 无手机 e2e 仅覆盖 GUI 窗口/交互，不覆盖手机连接、mirror 流式、采集/编码链路；40 min 稳定性为 GUI 空闲+轻交互，不等价于真机流式稳定性。

### UNVERIFIED

- **UNVERIFIED-1** 真实 `DroidExtend-Setup-3.0.0.exe`（admin/UAC）在真实 2.4.9 安装上的覆盖升级、升级后卸载保留用户数据、`/DELETEUSERDATA` 删除、`PrepareToInstall` settings 备份恢复、旧自启清理。本报告用 Inno 源码机制 + 最小夹具 + 重建安装器哈希证明机制与编译产物，未做真实 UAC 运行。
- **UNVERIFIED-2** 3.0.0 正式版在真实平板（`d1de99c4`，`RUNNING_LOCKED`）上的 mirror 流式、手机端连接/首帧/延迟，以及 40 分钟真机流式稳定性。本阶段只有无手机 GUI-only smoke 与 40 分钟 GUI 稳定性；阶段7/8 真机证据是旧版本构建，不能替代。
- **UNVERIFIED-3** 真实向 GitHub 发布 3.0.0（release 上传、资产清单、客户端「检查更新」指向 3.0.0）的远端行为；本报告仅核本地 `dist/` 与 `notes` 文件。

## 8. 结论（PASS，限定边界）

| 范围 | 结论 | 依据 |
|---|---|---|
| 门禁（fmt/clippy/cargo test/xtask check/verify-version/unittest） | **PASS** | §2，全部 exit 0（1265 passed / 44 tests OK） |
| s10 代码迁移审查（隐式 GUI、assets、release.py、xtask、Python 残留、版本 bump） | **PASS（附 MINOR-1/OBS）** | §3；自启副作用为 MINOR-1 |
| 3.0.0 产物与哈希 | **PASS** | §1；release exe == target/release；Setup 为修复后重建哈希 |
| MAJOR-1（升级卸载日志继承 + 旧运行时残留） | **关闭（机制+夹具+安装器），真实 UAC 运行列 UNVERIFIED-1** | §4 |
| 无手机 GUI e2e（smoke 38/38 + 40 min GUI 稳定性 PASS） | **PASS（仅 GUI-only；稳定性 06:55:52–07:35:56 终值 80 samples/7/7 交互/8 截图/RSS 峰值 25.05 MB/退出 0；`final_recheck` 与归档见 §5.3/§6）** | §5 |
| 文档/证据对账 | **PASS（附 MINOR-3 少量陈旧数字）；证据归档 MINOR-2 待 lead 07:38 重生成索引/ZIP** | §6 |
| 真机 mirror 流式 / 真实 UAC 升级 / 远端发布 | **UNVERIFIED** | §7 |

**总体**：在「本地可验证 + 无手机 GUI-only + 合成升级夹具」边界内 **PASS**；无未关闭 BLOCKER/MAJOR；MAJOR-1 已修复复核关闭；**MINOR-1 开放（lead 决策本阶段不修，已写入 release notes/验收报告为已知限制，列为后续改进）**；MINOR-2 待 lead 07:38 重建索引/ZIP 后关闭（07:38:40 尚未落盘）；MINOR-3 为文档/notes 少量陈旧数字（5/5 应为 7/7），不影响结论但建议发布前修正。发布前真实 UAC 升级安装与真机流式回归是不在本轮证据覆盖内的残余风险（UNVERIFIED-1/2）。

## 9. 独立复现命令

```powershell
$root = 'D:\dsh projects\droid-extend'
$cargo = 'C:\Users\15530\.cargo\bin\cargo.exe'
$py = 'C:\Python314\python.exe'
Set-Location $root
& $cargo fmt --manifest-path rust\Cargo.toml --all -- --check
& $cargo clippy --manifest-path rust\Cargo.toml --workspace --all-targets --offline -- -D warnings
& $cargo test --manifest-path rust\Cargo.toml --workspace --all-targets --offline
Push-Location rust; & $cargo run -p xtask --offline -- check; Pop-Location
Push-Location rust; & $cargo run -p xtask --offline -- verify-version; Pop-Location
& $py -m unittest discover -s tests -p 'test_*.py'
# 产物哈希
Get-FileHash dist\dx-app-3.0.0.exe, dist\DroidExtend.apk, dist\DroidExtend-Setup-3.0.0.exe, rust\target\release\dx-app.exe -Algorithm SHA256
# 复核 ISS 修复
Select-String -Path tools\installer\DroidExtend.iss -Pattern 'UninstallLogMode|InstallDelete|_internal|_runtime'
# 重跑升级夹具（独立目录，需 Inno Setup 6.7.3）
& $py 'D:\probe_test\stage10-fixture\run_fixture.py'  # 或 docs/evidence/stage10/upgrade-fixture/run_fixture.py（按该脚本要求参数/路径）
```

日志：`tools/tmp/stage10-verify/gates-*.log`、`gates-summary.txt`；证据：`docs/evidence/stage10/upgrade-fixture/**`、`D:\probe_test\stage10-fixture\run\**`、`D:\probe_test\stage10-e2e\evidence\**`。

## English Summary

**Stage 10 independent verification — DroidExtend 3.0.0 Release (Rust GUI default host / Python runtime removal).** Result: **PASS within the stated boundaries**; **0 open BLOCKER, 0 open MAJOR**. Verified at HEAD `26d8cf6` (feature commit `d35fb54`, branch `rust-rewrite`; 3.0.0 bump uncommitted), 2026-12-19 06:40–07:38 +08. The verifier only wrote `docs/evidence/stage10/verifier-report.md` and `tools/tmp/stage10-verify/**`; no source/script/config/installer/doc changes, no commit, no rebuild of lead artifacts.

- **Gates (independently re-run, all exit 0)**: `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets --offline -- -D warnings`; `cargo test --workspace --all-targets --offline` (29 test-result lines, **1265 passed / 0 failed / 0 ignored**); `xtask check` (37 suites, 1265 passed); `xtask verify-version` (`PASS (3.0.0, versionCode 76, 25 literals checked)`); Python unittest 44 OK (`Ran 44 tests in 12.474s OK`). Logs in `tools/tmp/stage10-verify/gates-*.log`.
- **Artifacts (re-hashed)**: `dist/dx-app-3.0.0.exe` 4,880,896 B `C384A023…DB77` (identical to `rust/target/release/dx-app.exe`); `dist/DroidExtend.apk` 162,083 B `40AE4E42…FC1D` (versionCode 76); `dist/DroidExtend-Setup-3.0.0.exe` 28,161,677 B `E659456FA46AEDCFD649254C9F85F7B88AAE2AEA03E53C4F3B12A14712EA8C5F` (rebuilt after MAJOR-1 fix at 07:13:43); `tools/installer/DroidExtend.iss` 24,452 B `019E730F…DFDE3`.
- **s10 migration audit**: removes the Python host (except `host/version.py`), legacy runtime and Python tests from the product; implicit GUI dispatch in `rust/dx-app/src/cli.rs:790` + `gui.rs:2939/2946` only for `DroidExtend.exe` with empty or `--minimized/--stream/--data-dir/--config` args; frontend moved to `rust/dx-shell/web` via `assets.rs`; `tools/release.py:349-374` builds `dx-app` with cargo and stages `dist/dx-app-<ver>.exe`; `auto_release.py` guards two removed legacy interop tests with `isfile`. Package payload contains no Python/`_internal` (installer `[Files]` checked); build/release tooling remains Python by design (OBS-2).
- **MAJOR-1 (found by verifier, fixed by lead, CLOSED)**: Inno Setup does not run the old uninstaller before an upgrade; default `UninstallLogMode=append` kept 2.4.9's catch-all `[UninstallDelete]` entries in `unins000.dat`, so uninstalling after upgrade would delete user data, and old `_internal`/`_runtime` would remain. Fix: `UninstallLogMode=overwrite` (`DroidExtend.iss:71`, Inno source `lmOverwrite` → `fdCreateAlways`; `Setup.Install.pas:2637-2649`, `Setup.UninstallLog.pas:1260-1261`) + `[InstallDelete]` for `{app}\_internal` and `{app}\_runtime` (ISS:213-225). Verified with Inno Setup 6.7.3 source, the archived reduced fixture `docs/evidence/stage10/upgrade-fixture/` (with_overwrite: `Will overwrite existing uninstall log`, `_internal` removed, settings/log/data_dir kept after uninstall, exe removed; without_overwrite control: `Will append…`, settings/log/data_dir all deleted) and the rebuilt installer hash. **Real UAC 2.4.9→3.0.0 upgrade/uninstall and `/DELETEUSERDATA` remain UNVERIFIED-1.**
- **No-phone GUI e2e (final)**: real release exe window + WebView2 smoke **PASS 38/38** (`D:\probe_test\stage10-e2e\evidence\smoke\report.md`, revised 07:24:05; two Phase-B checks reclassified to the expected Chinese update-confirm modal for old APK vc72, `raw_checks` keeps both false, `smoke.original.json` preserved; the post-stability `final_recheck` was still running at 07:38 and e2e finalizes SUMMARY/INVENTORY by ~07:41). 40-minute GUI stability **PASS**, 06:55:52→07:35:56 (+08), actual 2,403.6 s (planned 2,400): **80 samples**, window alive 80/80 (rate 1.0), responsive 80/80, unresponsive 0, crashes 0, **7/7 light interactions ok** (#1–#7: settings_open_close 300s, move_window 600s, minimize_restore 900s, about_open_close 1200s, settings_open_close 1500s, move_window 1800s, minimize_restore 2100s), screenshots non-blank 8/8, RSS first 24.17 → last 24.98, mean 24.76, peak 25.05 MB (+0.81), CPU 18.73 s total / 0.79% avg, threads 15→10, handles 329→324, no `[ERR]`, graceful WM_CLOSE exit 0 in 0.2 s, 0 leftover processes, 17/17 script checks ok, `pass=true`. Scope is **GUI-only** (no phone/streaming) — **not a real-device mirror or real-device streaming stability pass**; tablet `d1de99c4` is `RUNNING_LOCKED` → real-device streaming UNVERIFIED-2.
- **Docs/evidence reconciliation (version read at 07:37–07:38)**: CN acceptance report 73,872 B 07:33:22 and EN report 75,364 B 07:35:18 now have **0 placeholders** and match on artifact hashes (Setup `E659456F…`, dx-app `C384A023…`, APK `40AE4E42…`) and release notes `A609935E…` (18,965 B, 07:29:07, 0 placeholders); EN report carries the final stability numbers (80 samples, 7/7 interactions, 2,403.6 s, RSS mean 24.76 / peak 25.05 MB). **MINOR-3**: 4 CN report places (lines 23, 37, 248, 483) and the release notes (zh line 37 / en line 92) still say “about 80 samples, **5/5** light interactions” instead of **80 samples, 7/7** (stale mid-run figure; conclusion unaffected; recommended fix before publishing); the CN report also states MINOR-2 closed / MINOR-3 reconciled ahead of the 07:38 archive. **MINOR-2**: `EVIDENCE-INDEX.md` (9,573 B, 07:23:01) independently verified 22/22 entries match disk, but as of 07:38:40 it still predates `release/README.md`, `smoke/`, `stability/` and the final verifier report; lead scheduled regeneration of the index and `dist/Stage10-Evidence-and-Release.zip` at 07:38 — closure depends on that step (not yet on disk at verification cutoff).
- **Findings**: BLOCKER 0; MAJOR-1 closed; **MINOR-1 open** (`sync_autostart` side effects: any GUI start with isolated `--data-dir`/portable/corrupt default settings deletes the global `DroidExtend` scheduled task and HKCU Run value; `schtasks` success leaves a stale Run value) — **lead decision (07:25): not fixed before the 08:00 release window; documented as a known limitation in release notes / acceptance reports / follow-up improvements**, accepted risk for this release; GAP-1; MINOR-2 (index/archive pending lead 07:38 regeneration) + GAP-1/2/3; MINOR-3 (stale “5/5” → 7/7 in CN report and release notes); OBS-1..7; UNVERIFIED-1 (real UAC upgrade), UNVERIFIED-2 (real-device mirror streaming / 40-min real-device stability), UNVERIFIED-3 (remote GitHub release/update check).
- **Verdict**: **PASS within local, no-phone GUI-only and synthetic-fixture boundaries**; 0 open BLOCKER, 0 open MAJOR. Open items: MINOR-1 (accepted known limitation), MINOR-2 (pending lead archive regeneration), MINOR-3 (small stale doc figures). Not covered here: real UAC upgrade/uninstall and real-device streaming regression (UNVERIFIED-1/2), remote release (UNVERIFIED-3).
