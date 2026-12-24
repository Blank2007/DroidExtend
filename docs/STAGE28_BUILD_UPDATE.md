# 阶段 8：独立构建、版本与更新

> 依据：《DroidExtend 双进程拆分与接口设计阶段任务（修订版 v2）》§10（阶段 8）；架构基线 [STAGE21_ARCHITECTURE.md](STAGE21_ARCHITECTURE.md)（决策 D2、D6）；协议基线 [ENGINE_PROTOCOL.md](ENGINE_PROTOCOL.md)；前置阶段 [STAGE23_IPC.md](STAGE23_IPC.md)、[STAGE24_ENGINE.md](STAGE24_ENGINE.md)、[STAGE25_UI_BRIDGE.md](STAGE25_UI_BRIDGE.md)、[STAGE27_LIFECYCLE.md](STAGE27_LIFECYCLE.md)。英文版：[STAGE28_BUILD_UPDATE.en.md](STAGE28_BUILD_UPDATE.en.md)。

## 0. 结论摘要

- **独立构建**：`cargo xtask build` 支持 `apk`、`ui`、`engine`、`installer`、`all` 五个目标（`exe` 保留为 `ui` 的别名）。`ui` 只构建 `dx-app`（不依赖 Engine 侧的设备/显示/会话 crate），`engine` 只构建 `dx-engine`；产物分别是 `dist/dx-app-<版本>.exe`（安装为 `DroidExtend.exe`）与 `dist/dx-engine-<版本>.exe`（安装为 `DroidExtend.Engine.exe`）。`all` 依次构建 APK → UI → Engine → 安装包。
- **构建提交可见**：新增 `rust/dx-core/build.rs`，以 `DX_BUILD_COMMIT` → `git rev-parse --short=12 HEAD` → `unknown` 的顺序注入 `dx_core::BUILD_COMMIT`；`xtask build` 调用 cargo 时显式传入当前提交（即使 `git` 不在 PATH 上，只要 `GIT_EXE` 可用）。两个 exe 的 `--version` 现在都输出**应用版本 + 协议版本 + 构建提交**：
  `DroidExtend 3.3.2 (protocol 1.0, commit 6acad74f665a, stage 7: gui-app-integration)`（`dx-engine --engine --version` 输出 `DroidExtend Engine 3.3.2 (…)` 同结构行）；`--json` 给出 `version / protocol / commit / stage / stage_name / stage_summary`。UI 的 `--version` / `-V` 由 `dx-app` 本地回答，不依赖 Engine 可执行文件；其余参数仍透明转发给 Engine。
- **版本校验扩展**：`cargo xtask verify-version` 从 27 处增至 **38 处**字面量，并新增 `check_protocol_versions`：以 `dx-engine-protocol/src/version.rs` 的 `PROTOCOL_MAJOR / PROTOCOL_MINOR / SUPPORTED_MIN_MINOR / SUPPORTED_MAX_MINOR` 为准，核对 `dx-engine-protocol/src/lib.rs` 的断言、`envelope.rs` 的线格式断言以及 `docs/ENGINE_PROTOCOL.md` / `.en.md` 中的反引号常量；任一漂移或缺失都会让 `verify-version` 失败。
- **安装器与卸载**：`tools/installer/DroidExtend.iss` 安装两个 exe；安装前（`PrepareToInstall`）与卸载时（`[UninstallRun]`）都以 `taskkill /F /IM DroidExtend.Engine.exe /T` 结束 Engine 进程，避免文件占用。
- **更新脚本与回滚**：`dx-update` 生成的 `apply_update.ps1` 在所有平台下都先把安装目录里的 `DroidExtend.exe` 与 `DroidExtend.Engine.exe` 备份到 `<日志目录>/rollback`，安装器退出码为 0 才清理备份并重启新版本；非 0 时把两个 exe 恢复为旧版本并记录 `restored ... / rollback complete`，**不再启动新版本**，且保留失败的安装器以便诊断。
- **验证**：`cargo xtask verify-version` → PASS（3.3.2，versionCode 86，38 处字面量）；`cargo xtask check` → **PASS（53 suites；1673 passed；0 failed；6 ignored）**；`cargo xtask build ui`、`build engine`、`build all` 均 exit 0（安装包含两个 exe，`dist/DroidExtend-Setup-3.3.2.exe` 28,888,067 B）；`cargo xtask release --dry-run` 可用（零副作用，资产清单含 `dist/DroidExtend-Setup-<版本>.exe` 与 `dist/DroidExtend.apk`）。
- **未发版**：版本号仍为 3.3.2，本阶段没有发布新版本，也没有升级/回滚真实安装演练（需要管理员权限与桌面 UAC；以脚本级 e2e 测试覆盖成功/失败两条路径，见 §7）。

## 1. 范围与边界（任务 v2 §10）

任务原文要点：

- 构建：独立构建 UI、独立构建 Engine、完整构建（命令命名以 xtask 现状为准，如 `build ui / build engine / build all`）；产物名 `DroidExtend.exe`、`DroidExtend.Engine.exe`；APK 与现有流程不变。
- 版本：`set-version` 覆盖两个 exe 的版本字面量与协议版本常量；`verify-version` 扩展；两个 exe 的 `--version` 输出含应用版本 + 协议版本 + 构建提交。
- 启动时握手与兼容性检查；不兼容时提供明确错误和更新引导。
- 更新与安装（D6）：更新前安全停 Engine；安装器关闭两个进程；更新 UI 时处理文件占用与重启；失败回滚；`dx-update` 归 Engine。
- 自启动任务与现有参数保持不变（或按 D2 调整并记录）；ADB、FFmpeg、VDD 等现有依赖部署和修复机制保持；不要求普通用户手动运行 Engine；不引入不必要运行时依赖。
- 交付：独立构建命令、完整构建命令、版本兼容策略、更新与回滚流程、安装包验证结果。
- 验收：独立构建成功；完整安装包可安装并启动两个进程；升级/回滚演练通过；`cargo xtask release --dry-run` 可用。

本阶段**未**改动 Wire 协议编号或帧格式、`hello` 握手语义、前端命令契约（Bridge 参数/返回结构不变）；未改动应用版本号与 `versionCode`；APK 构建流程未改动。`dx-update` 仍由 Engine 进程执行（D6），UI 只转发更新命令与状态。

## 2. 构建命令

### 2.1 目标与产物（`rust/xtask/src/build.rs`）

| 目标 | 执行 | 产物 |
| --- | --- | --- |
| `apk` | 原生 Android 流程（JVM 测试、aapt2、javac、D8、zipalign、apksigner） | `dist/DroidExtend.apk` |
| `ui`（别名 `exe`） | `cargo build -p dx-app --release --offline` | `dist/dx-app-<版本>.exe`（安装为 `DroidExtend.exe`） |
| `engine` | `cargo build -p dx-engine --release --offline` | `dist/dx-engine-<版本>.exe`（安装为 `DroidExtend.Engine.exe`） |
| `installer` | Inno Setup 6 编译 `tools/installer/DroidExtend.iss` | `dist/DroidExtend-Setup-<版本>.exe` |
| `all` | `apk → ui → engine → installer` | 上述全部产物 |

- 输入清单：`UI_INPUTS`（8 项：xtask/build.rs、Cargo.toml、Cargo.lock、dx-app、dx-shell、dx-core、dx-engine-protocol、图标）；`ENGINE_INPUTS`（14 项：xtask/build.rs、Cargo.toml、Cargo.lock、dx-engine、dx-engine-protocol、dx-ipc、dx-core、dx-protocol、dx-device、dx-display、dx-media、dx-input、dx-session、dx-update）。`installer` 输入新增 `dist/dx-engine-<版本>.exe`。`--dry-run`（文本或 `--json`）列出程序是否可用、每步参数与输入是否存在，且不写任何文件。
- 用法：在 `rust/` 目录执行 `cargo xtask build ui`、`cargo xtask build engine`、`cargo xtask build all`；`cargo xtask build exe` 仍可用的别名；错误提示中的目标列表更新为 `apk, ui, engine, installer or all`。
- 实测（2026-12-24，本机，`GIT_EXE` 指向仓库外的 git）：`build ui` 10.2 s → `dist/dx-app-3.3.2.exe`（3,077,632 B）；`build engine` 10.5 s → `dist/dx-engine-3.3.2.exe`（6,121,472 B）；`build all` 29.5 s → `dist/DroidExtend-Setup-3.3.2.exe`（28,888,067 B，sha256 `2dd680911b621a6c88c31918daf2a2dcd179bdd5fe990625add830baabb89112`，安装器输入清单包含两个 exe）；APK 162,083 B。

### 2.2 安装包内容（`tools/installer/DroidExtend.iss`）

- `[Files]` 把 `dist/dx-engine-{#AppVer}.exe` 安装为 `{app}\DroidExtend.Engine.exe`，与 `dx-app` → `DroidExtend.exe` 并列；其余文件（APK、tools、assets 等）不变。
- `PrepareToInstall` 与 `[UninstallRun]` 都执行 `taskkill /F /IM DroidExtend.Engine.exe /T`，确保升级、修复、卸载都不会被正在运行的 Engine 占用文件。APK、ADB、FFmpeg、VDD 的部署与修复逻辑保持原样。

## 3. 版本与构建提交

### 3.1 版本号与协议版本

- 应用版本仍以 `rust/Cargo.toml` 的 `[workspace.package] version` 为唯一来源，`cargo xtask set-version <版本>` 同步两个 exe 的版本字面量、Android `versionCode`/`versionName` 等；APK 与现有流程不变。
- 协议版本由 `rust/dx-engine-protocol/src/version.rs` 的 `PROTOCOL_MAJOR`、`PROTOCOL_MINOR`、`SUPPORTED_MIN_MINOR`、`SUPPORTED_MAX_MINOR` 定义（当前 1.0，支持窗口 1.0–1.0），与应用版本解耦（D9）。
- `dx-engine/src/lib.rs` 的 `PROTOCOL_VERSION` 直接引用 `dx_engine_protocol` 的常量，不再复制字面量；`version_suffix()` 拼接 `protocol X.Y, commit <commit>, stage N: <名称>`。

### 3.2 构建提交（`rust/dx-core/build.rs`）

- 优先级：环境变量 `DX_BUILD_COMMIT`（`cargo xtask build` 会传入当前 HEAD 的前 12 位十六进制）→ 在 crate 目录执行 `git rev-parse --short=12 HEAD` → `unknown`（例如从源码压缩包构建、无 git 时）。脚本静默失败，不影响构建。
- `watch_git_head` 对 `.git/HEAD`（及 HEAD 指向的引用文件）登记 `rerun-if-changed`，切换分支/提交后无需 `cargo clean` 即可更新提交号。
- 暴露为 `dx_core::BUILD_COMMIT`，并有单元测试 `build_commit_is_hex_or_unknown` 约束其格式。

### 3.3 `--version` 输出

| 可执行文件 | 参数 | 输出 |
| --- | --- | --- |
| `DroidExtend.exe`（`dx-app`） | `--version` / `-V` | `DroidExtend <应用版本> (protocol <主>.<次>, commit <提交>, stage 7: gui-app-integration)` |
| `DroidExtend.exe` | `--version --json` | JSON：`ok / version / protocol / commit / stage / stage_name / stage_summary` |
| `DroidExtend.exe` | 其他任何参数（含 `--help`、子命令、`--fix-display`） | 与阶段 5 一致：`notify`、`--fix-display` 在本地处理，其余透明转发给 Engine |
| `DroidExtend.Engine.exe`（`dx-engine`） | `--version`（CLI 路径，与 `dx-app` 文案一致） | `DroidExtend <应用版本> (protocol <主>.<次>, commit <提交>, stage 7: gui-app-integration)` |
| `DroidExtend.Engine.exe` | `--engine --version`（引擎入口） | `DroidExtend Engine <应用版本> (protocol <主>.<次>, commit <提交>, stage 7: gui-app-integration)` |
| `DroidExtend.Engine.exe` | `--version --json` | 同上结构的 JSON |

`--version` 由 `dx-app` 本地处理，所以即使同目录没有 Engine 可执行文件也能输出版本（有测试 `version_works_without_the_engine_and_names_protocol_and_commit`）。单独的 `--version` 与 `-V` 才本地处理；带额外未知参数（如 `device --version`、`--version extra`）仍转发给 Engine。

## 4. 启动握手与兼容性

- 沿用阶段 2/4 实现的 `hello → hello_ack` 协商：Engine 校验 `protocol_major` 与 `min_minor <= PROTOCOL_MINOR <= max_minor`，不兼容时回复 `version_incompatible` 并关闭连接；UI 的 `EngineState` 进入 `incompatible`，界面提示更新并每 3 s 重试一次（见 [STAGE27_LIFECYCLE.md](STAGE27_LIFECYCLE.md) §2.2）。
- 本阶段 `verify-version` 新增的协议一致性校验保证 `dx-engine-protocol` 的常量、断言、兼容窗口与协议文档不会在版本变更时漂移：
  - `rust/dx-engine-protocol/src/version.rs`：`PROTOCOL_MAJOR`、`PROTOCOL_MINOR`、`SUPPORTED_MIN_MINOR`、`SUPPORTED_MAX_MINOR`；
  - `rust/dx-engine-protocol/src/lib.rs`：`assert_eq!(PROTOCOL_VERSION, ProtocolVersion::new(<major>, <minor>));`；
  - `rust/dx-engine-protocol/src/envelope.rs`：`assert_eq!(raw["protocol_version"], "<major>.<minor>");`；
  - `docs/ENGINE_PROTOCOL.md` 与 `docs/ENGINE_PROTOCOL.en.md` 中的四个反引号常量（`PROTOCOL_VERSION`/`PROTOCOL_MAJOR`/`PROTOCOL_MINOR`、`SupportWindow{major: M, min_minor: a, max_minor: b}`）。
- 应用版本与协议版本不要求相等：应用升级照旧发版，协议未变时 `SUPPORT_WINDOW` 不变。

## 5. 更新与回滚流程（`rust/dx-update`）

### 5.1 更新脚本 `apply_update.ps1`

1. 记录 `started; waiting for the running app to exit`，等待旧 UI 进程退出（按 PID）。
2. `app is gone; running the installer`：以 `-Wait` 启动安装器（`/SILENT /NORESTART /DIR=<安装目录>`），记录 `installer exit code <N>`。
3. 安装前先备份：`current executables backed up`（`<日志目录>/rollback/` 中保存 `DroidExtend.exe` 与 `DroidExtend.Engine.exe`；不存在则跳过）。
4. 退出码为 0：`starting the new build`（启动新版本）→ 删除备份与安装器 → `installer removed` → `done`。
5. 退出码非 0：`installer did not succeed; rolling back` → 逐项恢复两个 exe（`restored DroidExtend.exe` / `restored DroidExtend.Engine.exe`，或 `no backup ...`）→ `rollback complete` → 清理备份目录 → `done`；**不启动新版本**，失败的安装器保留用于诊断。
6. 模板占位符与测试同步：`render_ps_script_checks_exit_code_before_restart` 断言重启命令只出现在成功分支内。

### 5.2 更新链路的归属（D6）

- 下载、校验、应用更新全部在 Engine 进程内执行（`dx-engine` 的 `UpdateService`），UI 只通过 IPC 转发 `update_check / update_download / update_apply / update_cancel / update_state` 等命令并展示状态。
- 更新前安全停 Engine：UI 收到 `update apply` 后先 `ui_shutdown` / `engine_shutdown` 让 Engine 完成 drain 再退出，更新脚本随后等待旧 UI PID 退出并启动安装器；安装器在 `PrepareToInstall` 中结束残留 Engine。
- 自启动任务、ADB/FFmpeg/VDD 的部署与修复机制保持原样；普通用户不需要手动运行 Engine（UI 按 D2 权限方式自动拉起）。

## 6. 应急与失败路径

| 失败点 | 行为 |
| --- | --- |
| 安装器返回非 0 | 恢复两个旧 exe、不重启、保留安装器与日志 |
| 安装器找不到（路径错误） | `installer exit code` 非 0 或找不到可执行文件 → 走回滚分支 |
| Engine 可执行文件缺失 | 安装包内两份 exe 一起部署；缺失时 Engine CLI 报 `DX_ENGINE_EXE` 相关错误（阶段 5 既有行为） |
| 旧版本 UI 与新版本 Engine 协议不兼容 | `hello` 返回 `version_incompatible`，UI 显示不兼容提示并引导更新 |
| 更新后旧 Engine 仍在运行 | 安装器 `PrepareToInstall` 结束 `DroidExtend.Engine.exe`；卸载时 `[UninstallRun]` 同样处理 |

## 7. 测试与验证

### 7.1 新增/调整的测试

- `xtask`：`protocol_version_drift_is_reported`、`missing_protocol_constants_are_reported`（协议版本漂移/缺失报错），`version_fixture` 增补 `dx-engine-protocol` 文件并把字面量计数从 27 提到 38；`release.rs` 的 `make_fixture` 补齐 5 个支持文件；build 目标/清单测试覆盖 `ui`/`engine`/`exe` 别名。
- `dx-update`：新增 e2e `failed_installer_rolls_back_and_does_not_restart`（`fail-installer.flag` 让 `mock_update` 写出损坏的 `DroidExtend.exe`、删除 `DroidExtend.Engine.exe` 并退出 3，断言回滚恢复旧文件、未启动新版本、备份目录被清理、安装器保留）；`run_installer_waits_for_pid_runs_installer_with_args_restarts_and_cleans_up` 继续覆盖成功路径（备份、重启标记、清理自删除脚本）。
- `dx-app`：`version_is_handled_locally`、`version_output_names_version_protocol_and_commit`、`version_works_without_the_engine_and_names_protocol_and_commit`；`missing_engine_reports_a_clean_error` 改用会转发的 `device list`。
- `dx-engine`：`tests/stage3_cli.rs`、`tests/stage4_cli.rs` 更新版本字段断言；`dx-engine/src/cli/mod.rs` 的版本行同样包含协议版本与提交。
- 环境适配：`dx-update` 的两个安装器 e2e 测试在默认临时目录位于仓库内（`xtask check` 把 `TMP`/`TEMP` 指向 `target/xtask-tmp`）时改用 `%LOCALAPPDATA%\Temp` 作为临时根目录。原因：部分 Windows 主机上从受监控的源码树启动 exe（PowerShell `Start-Process`）可能延迟数十秒，导致原来的 40 s/15 s 截止时间偶发超时（阶段 7 日志已记录的 flake）；改用仓库外目录后这两个测试稳定在约 4 s 内完成。

### 7.2 门禁结果（2026-12-24）

- `cargo fmt --all`（已运行）。
- `cargo clippy --offline --workspace --all-targets`：无警告。
- `cargo xtask verify-version`：PASS（3.3.2，versionCode 86，38 处字面量）。
- `cargo xtask check`：**PASS（53 suites；1673 passed；0 failed；6 ignored）**。
- `cargo xtask build ui` / `build engine` / `build all`：exit 0；`build all` 产物 `dist/DroidExtend-Setup-3.3.2.exe`（28,888,067 B，含 `dx-app-3.3.2.exe` 与 `dx-engine-3.3.2.exe`）。
- `cargo xtask release --dry-run`：输出计划（版本 3.3.2、tag `v3.3.2`、资产 `dist/DroidExtend-Setup-3.3.2.exe` 与 `dist/DroidExtend.apk`），不写文件、不提交、不推送。
- 两个 exe 的 `--version` 实测包含应用版本、协议 1.0、12 位提交与阶段名；`dx-app --version --json` 输出 JSON。

### 7.3 未在本阶段执行的手工项

- 真实安装包的可视化安装、升级、回滚演练需要管理员权限与桌面 UAC 交互，本阶段未在会话内执行；成功/失败两条脚本路径分别由 `dx-update` 的 e2e 测试（真实 PowerShell、真实 `Start-Process`、真实 mock exe）覆盖。完整安装后启动两个进程的手工步骤记录在 `开发日志.md` §92，留待阶段 9 资源/性能验证时一并补做。

## 8. 改动文件

- 构建与版本：`rust/xtask/src/{build.rs,autorel.rs,main.rs,release.rs}`、`rust/dx-core/build.rs`（新增）、`rust/dx-core/src/lib.rs`、`rust/dx-app/Cargo.toml`、`rust/dx-app/src/cli/mod.rs`、`rust/dx-engine/src/{lib.rs,main.rs,cli/mod.rs}`。
- 更新与安装：`rust/dx-update/src/install.rs`、`rust/dx-update/tests/fixtures/mock_update.rs`、`tools/installer/DroidExtend.iss`。
- 测试与格式：`rust/dx-app/tests/launcher.rs`、`rust/dx-engine/tests/{pipe.rs,stage3_cli.rs,stage4_cli.rs}`、`rust/dx-core/src/{job.rs,session.rs}`（`cargo fmt` 调整）。
- 文档：本文件与英文版、`README.md` / `README.en.md` 进展句、`开发日志.md` §92、`CHANGELOG.en.md` §92。

## 9. 遗留与后续

- 阶段 9（资源占用与性能验证）与阶段 10 尚未开始。
- 真实安装/升级/回滚的桌面演练与“关闭两个进程后重启”的人工验证留到阶段 9 的资源验证环节补做，并记录结果。
- 应用版本仍为 3.3.2；本阶段改动只提交到 `main`，未发版。
