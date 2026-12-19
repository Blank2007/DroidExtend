# Stage 12 验证报告 — 2.4.9 应用内更新修复与 3.0.2（lead 复核）

> 日期：2026-12-19（Asia/Shanghai）
> 基线：`rust-rewrite`，开发 HEAD `893f2e9c797b34887306ff91f9be4e9c63364cf0`（`893f2e9`）；阶段 12 改动在发布前为未提交工作树（12 文件 +252/−66，另有本目录与报告新文件），发布时提交为 `de34e9aa68930fbea0579246f1c811a9a52967fa`（`de34e9a`）
> 版本说明：本文件在证据 ZIP 内的版本为发布前快照（14,919 B / `26934d5c…`）；docs 工作树版本在发布后回填 §8 与 GAP-1（并更新基线/结论行），未改写 ZIP 快照。
> 目标版本：**3.0.2**（稳定 hotfix，versionCode 78，24 处版本字面量）

## 0. 执行者与独立性声明（必读）

**本报告由 lead 执行，不是第三方独立验证。** 阶段 12 原计划的独立验证代理（stage5-verifier-3）在 2026-12-19 20:41–21:29 间多次因上游配额 HTTP 429 无法运行（同一原因也使文档代理 429 退出），因此由 lead 以「执行者之外的二次核对」方式完成本报告。为此本报告明确区分：

- **可独立复算的客观事实**：哈希、测试计数、文件大小、Inno Setup 日志与注册表值、探针 exit code——均已在本机重新执行/重算并附命令或证据路径；
- **lead 自己执行并同时复核的事项**（真实升级、探针、门禁）：已保留完整原始日志与产物，但同一执行者的复核不等同于第三方独立复现；
- **未完成独立复核的事项**列在 §6 UNVERIFIED，包括「由第三方验证员独立重跑真实 UAC 升级与探针」。

## 1. 结论

- **本地可验证范围内结论：PASS（带边界）**。
- **BLOCKER 0 / MAJOR 0 / MINOR 2（见 §4，发布前文档同步类，发布时关闭）/ OBS 4 / GAP 2（GAP-1 已由发布与 CI 关闭，见 §8）/ UNVERIFIED 3（见 §6）**。
- 根因、修复、回归测试、真实 2.4.9→3.0.2 升级（两次，含最终冻结包）、升级后冒烟 9/9、门禁 31 套件 / 1371 passed、APK 独立副本可复现、探针 6 个场景全部符合预期，均已复核。

## 2. 复核方法

1. 重新读取 `tools/installer/DroidExtend.iss` L315–400（hotfix 代码）、`rust/xtask/tests/stage9_packaging.rs` 新增 `mod iss_legacy_upgrade_dir`、`rust/xtask/src/release.rs` 的 `stale_pin_refs_detects_leftover_literals` 改动；
2. 与 Inno Setup 6.7.3 源码对照：`Setup.MainForm.pas`（Install 开头先 `ValidateDirEdit`，之后才读 `WizardDirValue`）、`Setup.WizardForm.pas`（`ValidateCustomDirEdit` 规则、`TidyUpDirName`、`InitializeWizard` 时机）、`Setup.Start.pas`（`InitializeWizard` 在 `MainForm.Create` 之后）；
3. 重新计算 `dist/` 三个 3.0.2 产物与 notes 的字节数/SHA256；核对 `D:\DroidExtend` 当前安装（exe 哈希、`_internal` 不存在、卸载注册表、`unins000.dat` 大小）；
4. 重新运行 `cargo test -p xtask --offline --test stage9_packaging`（27 passed）；复核 `docs/evidence/stage12/gates/` 的 `exitcodes.txt` 与 31 个 test-result 段（合计 1,371 passed / 0 failed）；
5. 复核 lead 探针 `docs/evidence/stage12/probe/` 的 6 个场景日志与 `results.json`（旧版无 hotfix 复现 exit 1；hotfix 版回退到注册表旧目录/默认目录；合法 `/DIR` 不受影响；19/19 路径规则判定）；
6. 复核真实升级证据 `docs/evidence/stage12/upgrade/`（19:58 首次，早期构建）与 `upgrade-final/`（20:40，最终冻结包，用户点击 UAC）：`real-install-final.log` 的 `Setup command line`、`Ignoring unusable /DIR value`、`Will overwrite existing uninstall log`、`Installation process succeeded.`，`before.json`/`after.json`/`upgrade-analysis.json`，`post-upgrade-smoke.json` 9/9；
7. 复核 APK 独立副本构建记录 `docs/evidence/stage12/build/apk-repro-build.txt`（clean 副本 8.0 s 重建，SHA 与主树一致）。

## 3. 逐项核对

### 3.1 根因（2.4.9 → 3.x 更新失败）

- 已安装 2.4.9 为 PyInstaller 6 onedir；从 `D:\DroidExtend\DroidExtend.exe` 提取 PYZ 并反汇编 `core` 模块，调用为 `upd.run_installer(res['path'], install_dir=os.path.dirname(HOST) ...)`；`host/webui/core.py` L15–16/L827–828 在冻结时 `__file__ = D:\DroidExtend\_internal\core.py` → `HERE=D:\DroidExtend\_internal`、`HOST=D:\DroidExtend`、`install_dir=D:\`。
- `host/update.py` 生成 `apply_update.ps1` 以 `/SILENT /NORESTART /DIR=D:\` 启动安装程序；Inno 6.7.3 `ValidateCustomDirEdit` 要求非 UNC 路径至少 4 字符且形如 `X:\`，静默模式在 `Install` 开头验证 `DirEdit`，失败 → `msgInvalidPath`（用户截图中文文案）→ 退出码 1。
- 用户机器 `D:\DroidExtend\updates\apply_update.log`：`18:34:45 app is gone; running the installer` → `18:35:03 installer exit code 1`，与截图一致。
- **判断：根因成立**（源码、已安装 exe 反汇编、旧日志、Inno 源码、用户截图五方一致）。

### 3.2 修复（`tools/installer/DroidExtend.iss` L315–400）

- `NormalizeInstallDir`：Trim、`/`→`\`、去尾部反斜杠（保留 `X:\`）；`IsUsableInstallDir`：长度 ≤240、UNC 需 `\\server\share` 形式、非 UNC 需 `X:\` 且长度 ≥4、拒绝 `/:*?"<>|` 与控制字符；`PreviousInstallDir`：按 HKLM64→HKLM32→HKCU64→HKCU32 读取卸载键 `Inno Setup: App Path` 并校验；`InitializeWizard`：若 `WizardForm.DirEdit.Text` 不可用，回退到旧路径或 `{localappdata}\Programs\{AppName}`，写日志 `Ignoring unusable /DIR value "%s"; installing to "%s" instead.`；合法值直接 `Exit` 不改。
- 时机正确：`InitializeWizard` 在 `TMainForm.Create`（`DirEdit` 已载入 `/DIR=`）之后、静默/交互安装的 `ValidateDirEdit` 之前；写入 `WizardForm.DirEdit.Text` 可被后续验证与 `WizardDirValue` 读到。
- 其它升级语义未被改动：`UninstallLogMode=overwrite`、`[InstallDelete]` 清旧 `_internal`/`_runtime`、`settings.json` 防御性备份恢复、自启项清理均保持 3.0.1 行为。
- **判断：修复正确且最小侵入**；2.4.9 旧 exe 无法修改，修复位置只能在新安装器。

### 3.3 回归测试与版本

- `rust/xtask/tests/stage9_packaging.rs` 新增 `mod iss_legacy_upgrade_dir` 3 测试：`InitializeWizard` 恢复不可用 `/DIR` 的脚本检查、`IsUsableInstallDir` 路径规则表、`PreviousInstallDir` 四个注册表 hive 读取。实测 `cargo test -p xtask --offline --test stage9_packaging` → **27 passed / 0 failed**（24→27）。测试断言针对 ISS 脚本内容与规则表，不等价于执行安装器；执行面由 lead 探针与真实升级覆盖（§3.5）。
- `release.rs::tests::stale_pin_refs_detects_leftover_literals` 改为从 fixture 推导版本/versionCode（31 行改动，仅测试），消除 bump 后硬编码失配；xtask 单元 87 passed。
- `cargo xtask bump patch`：3.0.1→3.0.2，versionCode 77→78，8 文件 24 处字面量；`verify-version` PASS。

### 3.4 门禁与产物（复核）

| 项 | 结果 | 复核 |
|---|---|---|
| fmt / clippy | exit 0 | `gates/exitcodes.txt`（20:26–20:28 首跑 + 20:48 复跑） |
| `cargo test --workspace --all-targets --offline` | 31 段 / **1,371 passed** / 0 failed / 0 ignored | 实读 `gates/cargo-test.txt` 各 `test result:` 段合计 |
| `cargo xtask check` | PASS，39 suites / 1,371 passed | `gates/xtask-check.txt` |
| `cargo xtask verify-version` | PASS（3.0.2, versionCode 78, 24 literals） | `gates/verify-version.txt` |
| `DX_SYSTEM_LANG=en` | exit 0 | `gates/en-locale-test.txt` |
| `dist/DroidExtend-Setup-3.0.2.exe` | 28,164,666 B / `6e5b974f…c14943` | 复核一致；20:37:17 冻结后未重建 |
| `dist/dx-app-3.0.2.exe` | 4,889,600 B / `1e177f74…e804a7` | 复核一致；与 `D:\DroidExtend\DroidExtend.exe` 相同 |
| `dist/DroidExtend.apk` | 157,987 B / `e7f0adda…c461f3` | 复核一致；vc78/3.0.2；干净副本重建同 SHA（`build/apk-repro-build.txt`） |
| `dist/notes-3.0.2.release.md` | 24,957 B / `823badd2…197a6b` | 复核一致（21:40 修订后） |

说明：Inno Setup 输出含时间戳，Setup 不可字节级复现（20:10 与 20:27 两次重建大小/哈希不同）；以 20:37:17 冻结包为最终发布包。APK 由 miniz_oxide 打包，可复现。

### 3.5 探针实验（lead 执行，低权限隔离）

证据：`docs/evidence/stage12/probe/`（`README.md`、`results.json`、6 份 setup 日志、3 个 ISS、`run_probe.ps1`）。AppId 改为独立 GUID、`PrivilegesRequired=lowest`、安装到 `D:\probe_test\stage12-probe\`，不触碰 `D:\DroidExtend`。

| 场景 | `/DIR=` | exit | 结果 |
|---|---|---|---|
| old（无 hotfix） | `D:\` | **1** | 复现用户报错 `You must enter a full path with drive letter` |
| probe（hotfix） | `D:\`（有旧注册表路径） | **0** | 安装到 `…\prev-install`，日志 `Ignoring unusable /DIR value ... instead.` |
| probe（hotfix） | `D:\`（无旧注册表） | **0** | 安装到默认 `%LOCALAPPDATA%\Programs\DroidExtendProbe12`，日志同；已清理 |
| probe（hotfix） | 合法 `…\explicit` | 0 | 按指定目录安装，无 `Ignoring` 行 |
| old（对照） | 合法 `…\old-valid` | 0 | 原版 Inno 接受合法 `/DIR` |
| matrix | — | 0 | 19/19 路径判定与 Inno 规则一致（`D:\`/`D:`/相对/坏字符/空 → false；`D:\dir`、UNC、带空格 → true） |

### 3.6 真实 2.4.9 → 3.0.2 升级（两次）

- 备份：`D:\DroidExtend`（2.4.9，153 文件 / 133,002,122 B）→ `D:\probe_test\backup-2.4.9`。
- **首次** 19:58:25（早期 3.0.2 构建 28,162,910 B / `d799ead9…`）：`-Verb RunAs` + `/SILENT /NORESTART /DIR=D:\`，用户点击 UAC，exit 0、20.28 s；证据 `upgrade/`。
- **第二次（最终冻结包）** 20:40:39–20:40:43（28,164,666 B / `6e5b974f…`）：先从备份恢复 2.4.9（153 文件、exe `69a1af1c…`），同参数重跑，用户点击 UAC，exit 0、6.12 s；证据 `upgrade-final/`。日志含 `Setup command line: ... /SILENT /NORESTART /DIR=D:\ ...`、`Ignoring unusable /DIR value "D:\"; installing to "D:\DroidExtend" instead.`、`Will overwrite existing uninstall log: D:\DroidExtend\unins000.dat`、`Installation process succeeded.`、`Need to restart Windows? No`。
- 升级后实测（21:33 再次复核）：`D:\DroidExtend\DroidExtend.exe` 4,889,600 B / `1e177f74…`；`_internal` 不存在；注册表 `DisplayVersion=3.0.2`、`App Path=D:\DroidExtend`、`Language=cn`、`Setup Version=6.7.3`；`unins000.dat` 17,961 B；`settings.json` 与升级前一致；目录 153→35 文件。
- 升级后冒烟 9/9（`upgrade-final/evidence/post-upgrade-smoke.json`）：`--version` 3.0.2、窗口 0.2 s、日志含 `DroidExtend v3.0.2 启动`/`webview built`/`tray icon ready`、关于页 3.0.2、`WM_CLOSE` exit 0 / 0.2 s、无残留进程、3 张截图非空白。

### 3.7 已知限制与快照差异

- 冻结 Setup 内嵌的 `README.md` 是 20:34 快照（84,714 B `fef7d648…`），其中阶段 12 段仍含 `RELEASE_FACTS` 占位标记且只记录 19:58 首次升级；仓库与 docs 的 README/日志/报告在发布前已改为完整事实。**不重建 Setup**（冻结哈希 6e5b974f… 为发布权威），此差异记录于验收报告与 notes 已知限制。
- 19:58 首次升级用的是早期构建；最终冻结包的 20:40 升级为权威证据。
- 未重跑 2.4.9 GUI 内「检查更新」的下载环节（只复现其最终命令 `/DIR=D:\`）；干净安装、真实卸载、3.0.0/3.0.1→3.0.2 升级未逐项演练。

## 4. 问题清单（发布前发现并处理）

| 编号 | 级别 | 状态 | 内容 |
|---|---|---|---|
| MINOR-1 | MINOR | 已处理（发布前） | `dist/notes-3.0.2.release.md` L41/L103 有重复词（`安装日志均含安装日志含` / `Both install logs contain The install log contains`）；L49/L111 未提冻结 Setup 内 README 快照；已由 lead 直接修正（修正后 24,957 B / `823badd2…197a6b`）。 |
| MINOR-2 | MINOR | 已处理（发布前） | README 阶段 12 段只写 19:58 首次升级、L75/L83 仍称「最终冻结包重新构建」；已改为两次升级（19:58 + 20:40 最终冻结包 6.12 s）并补 README 快照限制。 |

## 5. 观察（OBS）

- **OBS-1**：Inno Setup 输出不可字节级复现（内嵌时间戳）；同一 ISS 三次构建得到 28,162,910 / 28,162,908 / 28,164,666 B 三种结果。发布与文档以最终冻结包为准。
- **OBS-2**：`stage9_packaging` 新测试是对 ISS 脚本文本的静态断言 + 规则表，不能替代执行安装器；实际执行由 lead 探针（6 场景）与真实升级（2 次）覆盖。
- **OBS-3**：真实升级期间 `D:\DroidExtend\dist` 等旧目录在 2.4.9 备份中保留；升级后目录 35 文件，`updates\` 仅余 `apply_update.log`。
- **OBS-4**：阶段 12 无 Rust 产品代码改动，`dx-app-3.0.2.exe` 与 3.0.1 仅版本字面量与链接布局差异（4,889,600 B）；`classes.dex` 行为不变，APK 因 versionCode/versionName 变化而不同（157,987 B，与 3.0.1 同大小不同 SHA）。

## 6. 未验证 / 开放项（UNVERIFIED / GAP）

- **UNVERIFIED-1（第三方独立验证）**：独立验证代理因上游 429 未运行；本报告为 lead 自验。发布后建议由第三方或用户在干净环境复核。
- **UNVERIFIED-2（2.4.9 GUI 内下载→更新全链路）**：未重跑下载/校验/回执环节；只以旧更新器实际产生的参数 `/SILENT /NORESTART /DIR=D:\` 运行安装器复现并修复。
- **UNVERIFIED-3（其他升级/安装/卸载路径）**：全新安装（无旧注册表）、真实卸载与 `/DELETEUSERDATA`、3.0.0/3.0.1→3.0.2 覆盖安装、多语言安装界面未逐项演练。
- **GAP-1（真实发布与 CI）**：**已关闭（发布后）**——2026-12-19 21:52:35 +08 由 `cargo xtask release` 发布 `v3.0.2`（release id `489128311`，6 资产 API size/digest 与本地一致，`latest=v3.0.2`），`Rust CI` run `50495409668` 在发布提交 `de34e9a` 上 success；详见 §8 与验收报告 §5.2。
- **GAP-2（Rust 3.x GUI 程序内更新链）**：`checkUpdate`/`installUpdate` 仍为 `E_UNIMPLEMENTED`（ADR-008 GAP），非本热修复范围。

## 7. 复核用命令与证据索引

- 产物：`Get-FileHash -Algorithm SHA256 dist\DroidExtend-Setup-3.0.2.exe, dist\dx-app-3.0.2.exe, dist\DroidExtend.apk` → 见 §3.4；
- 测试：`Set-Location rust; cargo test -p xtask --offline --test stage9_packaging` → `27 passed`；
- 门禁：`docs/evidence/stage12/gates/`（`exitcodes.txt`、`run_gates.py`、`run_gates_final.py`、5 份日志）；
- 探针：`docs/evidence/stage12/probe/`；升级：`docs/evidence/stage12/upgrade/` 与 `upgrade-final/`；构建：`docs/evidence/stage12/build/`；
- 报告与 notes：`docs/阶段12-修复2.4.9应用内更新失败与3.0.2.md`、`docs/STAGE12_FIX_2_4_9_IN_APP_UPDATE_AND_3_0_2.en.md`、`dist/notes-3.0.2.release.md`；
- 归档：`docs/evidence/stage12/EVIDENCE-INDEX.md`、`INVENTORY.txt`、`SUMMARY.md`、`dist/Stage12-Evidence-and-Release.zip`。

## 8. 发布后回填（已完成）

- **发布**：2026-12-19 21:52:35 +08 `cargo xtask release` 成功：GitHub Release [`v3.0.2`](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.2)，release id `489128311`，`prerelease=false`、`draft=false`，`published_at` `2026-12-19T13:52:35Z`；发布后 `/releases/latest` 实测为 `v3.0.2`。
- **提交与 tag**：发布提交 `de34e9aa68930fbea0579246f1c811a9a52967fa`（短 `de34e9a`，父 `893f2e9`）；本地 annotated tag `v3.0.2` 对象 `dfa4e8a5ffbc5e66da0c88de5a6867dbf8f4e4fe`、GitHub API tag 对象 `5df2c3c187d1cf80152fecc9fda2d613c25bbdf9`，均指向 `de34e9a`；远端 `rust-rewrite` = `de34e9a`。
- **6 个资产**（GitHub API size/sha256 digest 与本地逐一一致）：`DroidExtend-Setup-3.0.2.exe` 28,164,666 / `6e5b974fd0c3ce98cac620ec41a9433dba7d354a8c3b522a34e7c98c1cc14943`；`DroidExtend.apk` 157,987 / `e7f0adda7ca33091568348f3150f5f0c6c353fe2c77c05ed5c65b20713c461f3`；`dx-app-3.0.2.exe` 4,889,600 / `1e177f74e205aff89d8c79dd6fa97f04a1d4012f18419542f91f182a11e804a7`；`Stage12-AcceptanceReport-zh.md` 34,050 / `d15c968801dce92fca1c097a865e5d2d21b80ab31999fe23096213ac56cb77ea`；`Stage12-AcceptanceReport-en.md` 35,858 / `7a1779d53f52597564b4c68cb57120eb5af768c44bff640941866a2fba8c1415`；`Stage12-Evidence-and-Release.zip` 1,309,913 / `5b1d4686cfd5b7146055d97a475798f959ecedf21d7ea27126c2f19c3fb5266b`。
- **发布正文**：21,275 字符，末尾含 `release` 自动追加的 6 资产中文「### 校验」表，与本地/API 一致。
- **CI**：`Rust CI` run [`50495409668`](https://github.com/Blank2007/DroidExtend/actions/runs/50495409668)（2026-12-19 21:52:27–21:56:26 +08）在 `de34e9a` 上 **success**。
- **回填范围与快照**：本节、`release/release-record.md`、验收报告 §5.2、README/README.en、ADR-014、开发日志 §78.3 / CHANGELOG §78.3；发布前 ZIP（含其内 `release/README.md`、本报告 14,919 B 版本、索引/清单/摘要）与 `dist/` 发布快照不改写，docs 工作树版本为发布后回填版本。
