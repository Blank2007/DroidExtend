# DroidExtend Rust 工作区（阶段 0 空壳）

<p align="center"><b>简体中文</b> · <a href="README.en.md">English</a></p>

> **阶段 0：基线与准入冻结。** 本目录目前只是 Cargo 工作区空壳：11 个成员 crate 的最小 `lib`/`main` 与单元测试，以及只提供 `version`、`check` 两个命令的 `xtask`。**不包含任何替换实现**，也**没有接入现有发布流程**；独立的 Rust CI 工作流已就绪（`.github/workflows/rust.yml`，不触及发布流程）。

## 当前状态

- **版本**：工作区版本为 `3.0.0-beta.1`（审计报告 §9.1 规划的 Rust 重写版本）；Python 实现当前版本同样标为 `3.0.0-beta.1`（见 `../host/version.py:30`）。阶段 0 基线期间未修改 `host/version.py`、`tools/installer/DroidExtend.iss` 或 `android/AndroidManifest.xml`；验收后发布的 3.0.0-beta.1 仅为阶段 0 云端备份升级版本标识，行为等同 2.4.9，不含任何 Rust 替换实现。两者版本号暂时相同，但互不影响：Rust 仍未接入发布流程。
- **代码状态**：10 个 `dx-*` crate 目前只导出身份常量 `CRATE_NAME`、`RESPONSIBILITY`、`VERSION` 和 `version()`；`dx-core` 额外定义 `STAGE`、`STAGE_NAME`、`STAGE_SUMMARY`（阶段 0 的唯一事实来源）；`dx-app` 额外导出 `banner()`，它的 `main` 只打印一行横幅。其余模块、协议实现和测试计划按审计报告 §9.1 在后续阶段加入。
- **依赖**：当前**零外部依赖**，可离线编译。`crossbeam`、`parking_lot` 等计划在后续阶段按需引入；不采用 Tokio（见审计报告 ADR-001，`../docs/Rust迁移深度审计报告.md:555` 起 / `../docs/RUST_AUDIT.en.md:557` 起）。
- **工具链**：`rust-version = "1.74"`（`[workspace.lints]` 需要 1.74+）。**尚未提交 `rust-toolchain.toml`**：MSVC 与 GNU 工具链的选择需按 ADR-012 在阶段 1 前确认（`../docs/Rust迁移深度审计报告.md:564` / `../docs/RUST_AUDIT.en.md:572`）。
- **验证状态**：2026-12-15 在 Windows 上使用 `cargo`/`rustc` 1.100.1（stable，MSVC）实测：`cargo test --workspace --offline` 通过 49 个单元测试（含 `xtask` 自身 16 个）；`cargo xtask check` 通过全部 22 个套件、49 个测试（含 `xtask` 自身 16 个，10 个 doc-test 套件各 0 个用例）；`cargo fmt --all -- --check` 与 `cargo clippy --workspace --all-targets --offline -- -D warnings` 均通过。`xtask check` 会把子进程的 `TMP`/`TEMP` 指向工作区内的 `target/xtask-tmp`，避免在受限完整性级别或受限共享临时目录的 Windows 环境中 rustdoc 无法创建临时目录（见下文 `xtask check`）
- **`Cargo.lock`**：未加入 `.gitignore`（本工作区包含二进制 crate），已随首次构建生成，随阶段 0 提交。
- **文档语言**：遵循根目录 `../AGENTS.md` 的双语要求，本目录文档以 `README.md`（中文）与 `README.en.md`（英文）成对维护。

## 目录职责

成员与职责依据审计报告 §7.2（`../docs/Rust迁移深度审计报告.md:425-439` / `../docs/RUST_AUDIT.en.md:427-441`），工作区内部依赖按 §7.3 的 DAG（`../docs/Rust迁移深度审计报告.md:441-469` / `../docs/RUST_AUDIT.en.md:443-471`）。阶段 0 中所有运行时 crate 都只有占位常量与单元测试，下表的“职责”是后续阶段的目标范围，括号内是规划阶段。

| 成员 | 职责（后续阶段目标） | 工作区内依赖 |
| --- | --- | --- |
| `dx-core` | 配置 schema、版本与迁移、路径与数据目录、日志、时钟、错误类型、版本/i18n、通知类型；保留全部 44 个配置键 | 无 |
| `dx-protocol` | DXS3 视频头，DXH1/DXP1/DXU1/DXL1/DXK1 载荷格式，9 字节触控记录 `<BHHI>`，时钟漂移辅助与测试向量（阶段 3） | `dx-core` |
| `dx-device` | ADB 子进程封装（超时/取消/终止）、设备发现、方向与物理尺寸、reverse 管理、APK 版本/安装/更新确认、USB/HDC 诊断；`AdbTransport` 可注入（阶段 2） | `dx-core` |
| `dx-display` | Win32 显示控制（CCD/DEVMODE/模式/拓扑/DPI）、虚拟显示器驱动状态/安装/卸载/启停/模式 XML/重载/重启、修复、自愈、`--fix-display` 后端；MttVDD 归属识别、模式表上限 90、关停 2 秒预算（阶段 4） | `dx-core` |
| `dx-media` | `DroidCapture.exe` / `ffmpeg` 子进程管理、参数、Annex-B/长度前缀读取、有界队列 ≤6 与背压、每 AU 时间戳、IDR 请求、崩溃重启/降级、编码器探测选择；未来 `CaptureBackend` trait；保留 C++ sidecar 与 ffmpeg（阶段 5） | `dx-core` |
| `dx-input` | 27184 端口监听、单活动连接、9 字节成帧、MOVE 折叠、手势/双击状态机、`MouseInjector` trait + Win32 `SendInput`、DPI/物理桌面映射、看门狗/卡键释放、带类型的 NOTICE（阶段 6） | `dx-protocol`、`dx-core` |
| `dx-session` | 状态机 Idle/Starting/Streaming/Stopping、StreamServer（accept/握手/单写者/上行/超时/背压）、pump、`_keep_link`、采集看门狗、显示/设备编排、时钟/恢复、可取消（阶段 3） | `dx-protocol`、`dx-device`、`dx-display`、`dx-media`、`dx-input`、`dx-core` |
| `dx-update` | GitHub Releases 查询、预发布排序、资产选择、SHA-256/大小/MZ/白名单校验、下载取消/进度、签名（待定）、`apply_update` 启动与结果回执、`update_dir` 策略、旧版本兼容；保留 `DroidExtend-Setup-*.exe` 资产名与 `/releases/latest` 响应兼容；保留 Inno 安装器；`--dry-run` 无副作用 | `dx-core` |
| `dx-shell` | Win32 窗口/消息循环、WebView2 环境与控制器、内嵌 HTML 前端加载、pywebview 兼容层或 Rust IPC、标题栏/DPI/主题、托盘、单实例、关闭/退出/关停钩子、类型化 Bridge 命令、启动日志、WebView2 检测、`--minimized`/`--stream` 由 app 组合；保持 HTML/CSS/JS 不变（阶段 7） | `dx-core`、`dx-session`、`dx-update` |
| `dx-app` | 入口与参数解析（`--fix-display`、`--minimized`、`--stream`）、启动顺序、组合根、轻量 `--fix-display` 二进制（不加载 WebView2/CLR）、日志/异常兜底；单实例在重型初始化之前 | `dx-core`、`dx-device`、`dx-display`、`dx-session`、`dx-shell`、`dx-update` |
| `xtask` | 工作区自动化：阶段 0 提供 `version` 与 `check`；后续 `build`/`release`/`provision` 等（阶段 9 替换 `tools/release.py`、`android/build.py`、`provision2.py`，保留 PowerShell/bat 驱动、Inno 与 Android 工具链） | `dx-core`（仅版本/阶段常量）、外部命令 |

依赖方向：`dx-app -> dx-shell -> dx-session -> {dx-protocol, dx-media, dx-device, dx-display, dx-input} -> dx-core`，无循环依赖；`dx-display` 不依赖 `dx-session`，`dx-media` 不依赖 `dx-display`，`dx-input` 不依赖 `dx-media`。`xtask` 只依赖 `dx-core` 以复用版本与阶段常量，不链接任何运行时 UI/采集 crate。

风险提示（后续阶段实现时须遵守，详见审计报告）：`dx-shell` 承载 WebView2 COM 与前端兼容层，`dx-update` 保留 Inno 安装器与资产命名兼容，`dx-app` 的单实例检查必须先于重型初始化。

## 命令

以下命令均在 `rust/` 目录内执行（Windows PowerShell 示例）：

```powershell
cd rust

# 1) 工作区版本、当前阶段、阶段摘要与成员列表
cargo xtask version
cargo run -p xtask -- version     # 与上面等价，不依赖别名

# 2) 运行全部测试并输出汇总（内部调用 cargo test --workspace --offline --no-fail-fast）
cargo xtask check
cargo run -p xtask -- check

# 3) 直接运行测试（不经过 xtask）
cargo test --workspace --offline

# 4) 查看阶段 0 占位二进制输出（cargo run -p dx-app）
cargo run -p dx-app

# 5) 查看 xtask 帮助
cargo xtask help

# CI（.github/workflows/rust.yml）中同样执行的检查
cargo fmt --all --check
cargo clippy --workspace --all-targets --offline -- -D warnings
```

`cargo xtask` 别名定义在 `.cargo/config.toml` 中（`[alias] xtask = "run --package xtask --"`），仅在 `rust/` 目录及其子目录内生效。

### `xtask version`

读取 `Cargo.toml` 的 `[workspace.package].version`，与编译进 `dx-core` 的 `VERSION` 比对；不一致时报错并返回退出码 2（重新执行命令会触发重建）。输出示例：

```text
DroidExtend workspace
  version : 3.0.0-beta.1
  stage   : 0 (baseline-and-freeze)
  summary : Stage 0: baseline and admission freeze; the workspace is an empty shell, no replacement code is written, and the release pipeline is untouched.
  members : 11 (dx-core, dx-protocol, dx-media, dx-display, dx-device, dx-input, dx-session, dx-update, dx-shell, dx-app, xtask)
```

（2026-12-15 使用 `cargo` 1.100.1 实测输出。）

### `xtask check`

- 执行 `cargo test --workspace --offline --no-fail-fast`：不联网，失败后仍继续跑完其余测试目标。
- 先原样回显 cargo 的 stdout/stderr，再输出按测试套件汇总的表格（列：`suite` / `result` / `passed` / `failed` / `ignored`）与 `TOTAL` 行，最后一行是 `Result: PASS` 或 `Result: FAILED` 及明细。
- 套件名解析自 stderr 的 `Running unittests <path> (target/debug/deps/<target>-<hash>.exe)` 与 `Doc-tests <crate>` 行（Windows 下路径分隔符会统一成 `/`）；结果解析自 stdout 的 `test result: ok/FAILED. N passed; M failed; K ignored; ...` 行。有套件行但缺少对应结果时标记为 `NO RESULT` 并判失败。
- 退出码：`0` = 全部通过且 cargo 退出码为 0；cargo 本身失败时沿用 cargo 的退出码（测试失败通常为 `101`）；`2` = 用法错误、缺少 `Cargo.toml` 或无法启动 cargo；cargo 退出码为 0 但某套件缺少结果时返回 `1`。
- 子进程 `cargo test` 的 `TMP`/`TEMP` 指向工作区内的 `target/xtask-tmp`（目录自动创建，位于已忽略的 `target/` 下），这样 doc-test 的 rustdoc 临时目录不依赖用户共享临时目录；在本机低完整性级别环境（可执行文件继承 Low Mandatory Level 时无法写入 Medium 完整性级的 `%TEMP%`）中，这是 `cargo xtask check` 能通过的必要条件。
- 已知限制：汇总按顺序配对套件行与结果行；在 `--no-fail-fast` 下若某个测试目标编译失败而根本不产生 `Running` 行，表格不会列出该目标，只能从 cargo 原始输出和退出码看出失败。后续阶段再完善。

### 测试与 lint 约定

- 工作区统一 lint（`[workspace.lints]`）：`unsafe_code = "deny"`、`unused_must_use = "deny"`、`missing_docs = "warn"`、`rust_2018_idioms = "warn"`、`unreachable_pub = "warn"`，以及 `clippy::all = "warn"`；所有成员通过 `[lints] workspace = true` 继承。
- 当前所有 crate 均 `publish = false`。
- `xtask` 自身有 16 个单元测试（解析工作区清单、解析 cargo 输出、汇总渲染、退出码映射与检查用临时目录）；`members_match_root_manifest` 与 `manifest_version_matches_dx_core` 会校验 `rust/Cargo.toml` 与 `xtask` 内的成员列表、版本是否一致。

## 与发布流程 / CI 的关系

- **未接入现有发布流程**：`tools/release.py` 仍从 `host/version.py` 读取 `APP_VERSION`（当前为 `3.0.0-beta.1` 阶段 0 预发布备份版本，见 `../host/version.py:30`；前一个稳定版为 `2.4.9`），同步写入 `tools/installer/DroidExtend.iss`，再构建 APK/exe/安装包、打标签、创建 GitHub Release 并上传资产（见 `../tools/release.py:10-17` 及 `current_version()` / `set_version()`）。它不读取 `rust/Cargo.toml`，也不调用 `cargo` 或 `xtask`；本工作区不修改它的任何输入。为阶段 0 预发布备份，`release.py` 仅新增 `--branch` 与 `--asset` 参数（用于推送指定分支并附带报告/证据资产），发布流程本身未替换、Rust 仍未接入。
- **Rust CI 独立就绪**：新增的 `.github/workflows/rust.yml` 在 `push`/`pull_request` 且改动涉及 `rust/**` 或该工作流本身时运行（`windows-latest`），依次执行 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets` 与 `cargo run -p xtask -- version/check`。原有 `../.github/workflows/ci.yml` 仍只有 `guards`（Python 静态检查、单元测试、版本号一致性、禁止写死开发机路径等）与 `android` 两个 job，不含 `cargo` 步骤；本工作区不替换发布流程。
- **分阶段计划**（审计报告 §9.1，`../docs/Rust迁移深度审计报告.md:648-666` / `../docs/RUST_AUDIT.en.md:652-668`）：Rust CI 已随阶段 0 建立，阶段 1 起随各 crate 实现扩展测试与检查，且仍不替换发布；阶段 2–8 按 `dx-device` → `dx-protocol`/`dx-session` → `dx-display` → `dx-media` → `dx-input` → `dx-shell` → `dx-update`/`dx-app` 的顺序迁移；阶段 9 由 `xtask` 替换 `tools/release.py`、`android/build.py`、`provision2.py`（旧 `release.py` 保留为回退），阶段 10 删除 Python 实现。
- **阶段 0 其他冻结文档**：协议、配置、功能与兼容矩阵、架构决策记录、性能基线与测试计划等以 `docs/` 下的对应文档为准；本目录不复制这些内容，只引用审计报告作为工作区布局依据。

## 许可

与仓库其余部分一致，采用 MIT 许可（见 `../LICENSE`）。
