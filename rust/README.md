# DroidExtend Rust 工作区（阶段 14 · 3.2.0）

<p align="center"><b>简体中文</b> · <a href="README.en.md">English</a></p>

> **阶段 14：补齐五个缺失功能（3.2.0）。** 3.0/3.1 的 Rust GUI 里有 5 个界面入口返回 `E_UNIMPLEMENTED`——「检查更新」「下载并安装」「测一下数据线速度」「光标绘制检测」「安装 USB 驱动」。3.2.0 把它们全部补齐，行为对齐 2.4.9 旧 Python 版：`dx-update` 从脚手架变为完整实现（WinHTTP FFI、手动重定向 + 域名白名单、SHA-256/大小/MZ/PE 校验、`.part` 原子落盘、256 KB 进度、取消、200 MB 上限、`update_dir`、`run_installer` 写 `apply_update.ps1` 隐藏安装并自动重启），`dx-shell` 接入程序内更新状态机与自动检查，`dx-app` 补齐数据线测速、光标绘制检测与 USB 驱动安装。3.2.0 于 2026-12-20 发布（versionCode 80，`APP_DATE=2026-12-20`），详见 GitHub Releases 与[阶段 14 验收报告](../docs/阶段14-补齐五个缺失功能：程序内更新测速光标检测与USB驱动.md)。

> 关联文档：[阶段 14 验收报告](../docs/阶段14-补齐五个缺失功能：程序内更新测速光标检测与USB驱动.md)（英文：[STAGE14_IN_APP_UPDATE_LINKSPEED_CURSOR_USB_DRIVER.en.md](../docs/STAGE14_IN_APP_UPDATE_LINKSPEED_CURSOR_USB_DRIVER.en.md)）、[阶段 13 验收报告](../docs/阶段13-UAC自提权去窗口与日志两档.md)（英文：[STAGE13_UAC_ELEVATION_WINDOWLESS_LOGS.en.md](../docs/STAGE13_UAC_ELEVATION_WINDOWLESS_LOGS.en.md)）、[ADR](../docs/ADR.md)（英文：[ADR.en.md](../docs/ADR.en.md)，阶段 14 决策见 ADR-016）、[配置兼容冻结清单](../docs/配置兼容冻结清单.md)、[协议冻结清单](../docs/协议冻结清单.md)、[Rust 迁移深度审计报告](../docs/Rust迁移深度审计报告.md)。

## 当前状态

- **版本**：`rust/Cargo.toml` 的 `[workspace.package].version` 是唯一版本源（当前 `3.2.0`，2026-12-20，Android `versionCode 80`、`APP_DATE=2026-12-20`）；`dx-core::VERSION` 由它编译而来，`cargo xtask verify-version` 校验其余版本字面量（`Cargo.lock`、契约测试、`AndroidManifest.xml`、安装器脚本等）。
- **阶段常量**：`dx-core` 的 `STAGE = 7` / `STAGE_NAME = "gui-app-integration"` 仍是历史值（阶段 7 之后没有再改）；`dx-app --version` 输出 `DroidExtend 3.2.0 (stage 7: gui-app-integration)`，`cargo xtask version` 的 `stage` / `summary` 行同理。
- **代码状态**：11 个成员全部已实现，没有占位 crate：`dx-core`、`dx-protocol`、`dx-device`、`dx-session`（阶段 1–3）、`dx-display`（阶段 4）、`dx-media`（阶段 5）、`dx-input`（阶段 6）、`dx-shell` 与 `dx-app` GUI（阶段 7）、`dx-update`（阶段 14 完成，此前只是脚手架）、`dx-app` 的投屏编排与五个入口（阶段 8–14）、`xtask`（阶段 9 起接管构建/发版，阶段 11 成为唯一入口）。
- **配置 schema v1**：48 个已知键 = 冻结的 44 键 + `schema_version`（=1）+ `theme`（默认 `auto`）+ `auto_extra`（默认 `""`）+ `log_verbose`；保留未知键；高版本 schema 只读且拒绝保存；损坏文件隔离为 `settings.json.corrupt-<unix_ms>`，并可恢复/拒绝 `.bak`；保存前备份旧有效文件；canonical JSON（UTF-8 无 BOM、LF、2 空格、键排序、无尾换行）；进程内按路径加锁 + 同目录临时文件 fsync + 原子替换。3.2.0 未改动 schema：`check_updates` / `check_prerelease` / `update_offered` 都是既有键，旧配置直接兼容。
- **依赖**：`dx-core` 用 `serde = 1`（derive）与 `serde_json = 1`；`dx-device` 用 `miniz_oxide = 0.8.9`（`default-features = false`、`features = ["with-alloc"]`）做 APK manifest DEFLATE；`dx-update` 用 `sha2 = 0.11` 与 `url = 2.5`（WinHTTP 直接 FFI，不引入 `windows` / `reqwest` 这类 crate）；`dx-shell` 用 `serde_json = 1`，Windows 目标下用 `tao = 0.38` 与 `wry = 0.58`；`dx-protocol`、`dx-media`、`dx-display`、`dx-input`、`dx-session`、`dx-app` 只依赖工作区 crate；`xtask` 用 `dx-core`、`miniz_oxide` 与 `serde_json`。不采用 Tokio/crossbeam/parking_lot，全部用 `std` 线程、`sync_channel`、`Mutex`/`Condvar` 与 `TcpListener`（ADR-001）。`Cargo.lock` 已入库并固定依赖版本。
- **工具链**：`rust-toolchain.toml` 固定 `channel = "1.100.1"`、`profile = "minimal"`、`components = ["rustfmt", "clippy"]`（x86_64-pc-windows-msvc）；`rust-version = "1.74"` 仅表示最低声明。CI 与本地使用同一固定工具链。
- **验证状态**（阶段 14，2026-12-20）：最终门禁 39 suites / 1458 passed / 0 failed / 4 ignored（`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test --offline --workspace`、`verify-version` 与 `DX_SYSTEM_LANG=en` 全绿；`xtask check` 未在最终轮重跑，首轮因 xtask TMP 隔离目录完整性级别导致更新安装测试挂起，属环境限制）；GUI 自动化探针 `probe_ui_actions_final` 19/19、`probe_linkspeed_final` 8/8、全量镜像 e2e 163/163、真实更新链（3.0.9 测试构建 → 3.1.0）27/28（唯一失败项为预期 N/A）；最终产物 `dist/dx-app-3.2.0.exe` 5,450,240 字节（SHA256 `d8b829f3b6cc9d04b792749fe925ccccb63d947eca0037d23fcdaf0a13b002fb`）、`dist/DroidExtend.apk` 157,987 字节（SHA256 `37064405f83ad24059123363f6b09f6969de5fb9cd904ce514d164ec344fab96`，versionCode 80）。40 分钟稳定性按用户要求未重跑；Setup 与发布事实见验收报告。
- **`Cargo.lock`**：未加入 `.gitignore`（工作区包含二进制 crate），随每次版本变更提交。
- **文档语言**：遵循根目录 `../AGENTS.md` 的双语要求，本目录文档以 `README.md`（中文）与 `README.en.md`（英文）成对维护。

## 目录职责

成员与职责依据审计报告 §7.2（`../docs/Rust迁移深度审计报告.md`），工作区内部依赖按 §7.3 的 DAG。阶段 1–14 已实现下表全部职责；括号内是完成的阶段。

| 成员 | 职责 | 工作区内依赖 |
| --- | --- | --- |
| `dx-core` | 配置 schema、版本与迁移、路径与数据目录、日志、时钟、错误类型、版本/i18n、通知类型；保留全部 44 个配置键（**阶段 1 已实现**） | 无 |
| `dx-protocol` | DXS3 视频头，DXH1/DXP1/DXU1/DXL1/DXK1 载荷格式，9 字节触控记录 `<BHHI>`，时钟漂移辅助与测试向量（**阶段 3 已实现**；覆盖 438 条冻结向量，不做注入与网络） | `dx-core` |
| `dx-device` | ADB 子进程封装（超时/取消/终止）、设备发现、方向与物理尺寸、reverse 管理、APK 版本/安装/更新确认、USB/HDC 诊断；`AdbTransport` 可注入（**阶段 2 已实现**） | `dx-core` |
| `dx-display` | Win32 显示控制（CCD/DEVMODE/模式/拓扑/DPI）、虚拟显示器驱动状态/安装/卸载/启停/模式 XML/重载/重启、修复、自愈、`--fix-display` 后端；MttVDD 归属识别、模式表上限 90、关停 2 秒预算（**阶段 4 已实现**） | `dx-core` |
| `dx-media` | `DroidCapture.exe` / `ffmpeg` 子进程管理、参数、Annex-B/长度前缀读取、有界队列 ≤6 与背压、每 AU 时间戳、IDR 请求、崩溃重启/降级、编码器探测选择；`CaptureBackend` trait（**阶段 5 已实现**） | `dx-core` |
| `dx-input` | 27184 端口监听、单活动连接、9 字节成帧、MOVE 折叠、手势/双击状态机、`MouseInjector` trait + Win32 `SendInput`、DPI/物理桌面映射、看门狗/卡键释放、带类型的 NOTICE（**阶段 6 已实现**） | `dx-protocol`、`dx-core` |
| `dx-session` | 状态机 Idle/Starting/Streaming/Stopping、StreamServer（accept/握手/单写者/上行/超时/背压）、pump、`_keep_link`、采集看门狗、显示/设备编排、时钟/恢复、可取消（**阶段 3 实现会话内核，阶段 8 起接入真实采集/显示/投屏编排**） | `dx-protocol`、`dx-device`、`dx-display`、`dx-media`、`dx-input`、`dx-core` |
| `dx-update` | 程序内更新（**阶段 14 已完整实现**）：GitHub Releases 查询（`latest` 与发布列表、预发布排序）、资产选择（`DroidExtend-Setup-*.exe`）、SHA-256/大小/MZ/PE 校验、`update_dir` 策略、WinHTTP 下载（手动重定向 + 域名白名单、200 MB 上限、256 KB 进度、取消、`.part` 原子落盘）、`run_installer` 写 `apply_update.ps1`（等当前 PID 退出 ≤180 s → 静默 `/SILENT /NORESTART /DIR=<安装目录>` → 重启新 exe → 删安装包/脚本 → `apply_update.log`）；代理顺序 环境变量 > IE 系统代理（`WinHttpGetIEProxyConfigForCurrentUser`，不实现 PAC）> 直连。代码签名与安装结果回执仍为 ADR-008 的后续项 | `dx-core`、`dx-device`，外部 `sha2`、`url` |
| `dx-shell` | 原生窗口（tao/wry + WebView2）、内嵌前端桥、托盘、单实例、原生主题与关闭状态机、UAC 自提权（阶段 13）、程序内更新状态机 `idle/downloading/installing/quitting/error` 与启动后自动检查（阶段 14） | `dx-core`、`dx-session`、`dx-update`，外部 `serde_json` 与 Windows 目标下的 `tao`/`wry` |
| `dx-app` | 入口与参数解析、启动顺序、组合根、`HostBackend`、`device`/`proto`/`session`/`display`/`media`/`input`/`gui` 子命令、`--fix-display`、日志/异常兜底；阶段 14 补齐数据线测速（`adb reverse tcp:27199` + 手机 `toybox nc`）、光标绘制检测（15 个系统光标 → `diagnostics\cursor-report-YYYYMMDD-HHMMSS.zip`）与 USB 驱动安装（随包 inf 或官方下载地址） | 其余全部运行时 crate |
| `xtask` | 工作区自动化：`version`、`check`、`verify-version`、`hash`、`build-info`、`build`（apk/exe/installer/all）、`set-version`、`bump`、`release`、`auto-release`；阶段 11 起是构建/发版/版本号的唯一入口 | `dx-core`、`miniz_oxide`、`serde_json` |

依赖方向：`dx-app -> dx-shell -> dx-session -> {dx-protocol, dx-media, dx-device, dx-display, dx-input} -> dx-core`，另有 `dx-shell -> {dx-update, dx-core}`、`dx-update -> {dx-device, dx-core}`、`dx-input -> dx-protocol`、`xtask -> dx-core`，无循环依赖；`dx-display` 不依赖 `dx-session`，`dx-media` 不依赖 `dx-display`，`dx-input` 不依赖 `dx-media`。`xtask` 不链接任何运行时 UI/采集 crate。

风险提示（实现时必须遵守）：`dx-shell` 承载 WebView2 COM 与内嵌前端桥，`dx-update` 的校验与安装路径必须保持「任何一条不过就不安装」，`dx-app` 的单实例检查必须先于重型初始化。

## 命令

以下命令均在仓库根目录或 `rust/` 目录内执行（Windows PowerShell 示例）：

```powershell
cd rust
<# 1) 工作区版本、阶段、阶段摘要与成员列表 #>
cargo xtask version
cargo run -p xtask -- version     # 与上面等价，不依赖别名

<# 2) 运行全部测试并输出按套件汇总（内部调用 cargo test --workspace --offline --no-fail-fast） #>
cargo xtask check

<# 3) 校验所有版本字面量与 Cargo.toml 一致 #>
cargo xtask verify-version

<# 4) 构建产物到 dist/（APK / exe / Inno 安装包 / 全部；可加 --dry-run 只看计划） #>
cargo xtask build apk
cargo xtask build exe
cargo xtask build installer
cargo xtask build all

<# 5) 版本号与发布（版本字符串变化时 bump 才递增 versionCode） #>
cargo xtask bump patch                 # 或 minor | major
cargo xtask set-version 3.2.0
cargo xtask release 3.2.0 --notes dist\notes-3.2.0.release.md
cargo xtask auto-release 3.2.1 --notes dist\notes-3.2.1.release.md   # beta 预发布

<# 6) 直接运行测试（不经过 xtask） #>
cargo test --workspace --all-targets --offline

<# 7) 运行 dx-app #>
cargo run -p dx-app -- --version
cargo run -p dx-app -- --help
cargo run -p dx-app -- gui
cargo run -p dx-app -- display help
cargo run -p dx-app -- media help
cargo run -p dx-app -- input help

<# 8) 查看 xtask 帮助 #>
cargo xtask help

<# CI（.github/workflows/rust.yml）中同样执行的检查 #>
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
```

`cargo xtask` 别名定义在 `.cargo/config.toml` 中（`[alias] xtask = "run --package xtask --"`），仅在 `rust/` 目录及其子目录内生效；在仓库根目录也可以用 `cargo run --manifest-path rust\Cargo.toml -p xtask -- <cmd>`。

### `dx-app` 子命令

`dx-app` 是宿主入口，`gui` 是原生 DroidExtend 窗口（阶段 7 起）；其余子命令不打开窗口，供验证与排障使用，`--json` 时 stdout 仅输出 JSON，退出码 `0` 成功、`1` 运行错误、`2` 用法错误。常用形态：

```powershell
dx-app.exe --version                                  # DroidExtend 3.2.0 (stage 7: gui-app-integration)
dx-app.exe --help
dx-app.exe gui [--minimized] [--stream] [--data-dir DIR] [--config FILE]
dx-app.exe --fix-display [--no-box] [--json]          # 轻量修复显示拓扑，不加载 WebView2
dx-app.exe device devices --json                      # ADB / 设备 / APK / reverse
dx-app.exe device prepare --serial d1de99c4 --no-reinstall --answer-update yes
dx-app.exe proto header --width 1920 --height 1080 --fps 60 --note "NVENC VBR Q20 · 40Mbps" --stamp 1000000
dx-app.exe session run --replay tests/fixtures/stage3/replay-320x180-2s.h264 --fps 60 --duration 8 --json --no-log
dx-app.exe display status --json                      # status/scan/extend/mirror/retarget/attach/detach/stop/topology/release/vdd/xml/self-heal/power-off
dx-app.exe media list --json                          # list / capture (native|ddagrab|gdigrab)
dx-app.exe input help                                 # serve / map / desktop / auth-vector
```

- 全局选项：`--version`/`-V`、`--help`/`-h`、`--json`、`--data-dir DIR`、`--config PATH`、`--legacy-settings PATH`、`--migrate-legacy`、`--migrate-old-data`、`--no-migrate`、`--save`、`--log PATH`、`--no-log`。
- `gui` 通过 `HostBackend` 驱动内嵌前端：快照、日志、表单设置、会话/设备/显示编排、条款接受、重置与退出清理；阶段 14 起还包括「检查更新 / 下载并安装 / 测一下数据线速度 / 光标绘制检测 / 安装 USB 驱动」五个入口。
- 在 DSH 这类沙箱会话中，工作区内 exe 无法写工作区外路径（`os error 5`）；做真实场景时把 release 版 `dx-app.exe` 复制到工作区外（如 `D:/probe_test/`）再运行。

### `xtask version`

读取 `Cargo.toml` 的 `[workspace.package].version`，与编译进 `dx-core` 的 `VERSION` 比对；不一致时报错并返回退出码 2（重新执行命令会触发重建）。输出示例（2026-12-20 使用 `cargo` 1.100.1 实测，`stage` / `summary` 是阶段 7 的历史值）：

```text
DroidExtend workspace
  version : 3.2.0
  stage   : 7 (gui-app-integration)
  summary : Stage 7: GUI and application integration; dx-shell hosts the native tao/wry window with a webview bridge, tray, single-instance guard, native theme and close state machine, while dx-app implements the headless-testable HostBackend (snapshot, logs, form settings, session/device/display orchestration, terms, reset and shutdown clean-up) for the embedded web UI.
  members : 11 (dx-core, dx-protocol, dx-media, dx-display, dx-device, dx-input, dx-session, dx-update, dx-shell, dx-app, xtask)
```

### `xtask check`

- 执行 `cargo test --workspace --offline --no-fail-fast`：不联网，失败后仍继续跑完其余测试目标。
- 先原样回显 cargo 的 stdout/stderr，再输出按测试套件汇总的表格（列：`suite` / `result` / `passed` / `failed` / `ignored`）与 `TOTAL` 行，最后一行是 `Result: PASS` 或 `Result: FAILED` 及明细。
- 套件名解析自 stderr 的 `Running unittests <path> (target/debug/deps/<target>-<hash>.exe)` 与 `Doc-tests <crate>` 行（Windows 下路径分隔符会统一成 `/`）；结果解析自 stdout 的 `test result: ok/FAILED. N passed; M failed; K ignored; ...` 行。有套件行但缺少对应结果时标记为 `NO RESULT` 并判失败。
- 退出码：`0` = 全部通过且 cargo 退出码为 0；cargo 本身失败时沿用 cargo 的退出码（测试失败通常为 `101`）；`2` = 用法错误、缺少 `Cargo.toml` 或无法启动 cargo；cargo 退出码为 0 但某套件缺少结果时返回 `1`。
- 子进程 `cargo test` 的 `TMP`/`TEMP` 指向工作区内的 `target/xtask-tmp`（目录自动创建，位于已忽略的 `target/` 下），这样 doc-test 的 rustdoc 临时目录不依赖用户共享临时目录。
- 已知限制：汇总按顺序配对套件行与结果行；在 `--no-fail-fast` 下若某个测试目标编译失败而根本不产生 `Running` 行，表格不会列出该目标，只能从 cargo 原始输出和退出码看出失败。

### 测试与 lint 约定

- 工作区统一 lint（`[workspace.lints]`）：`unsafe_code = "deny"`、`unused_must_use = "deny"`、`missing_docs = "warn"`、`rust_2018_idioms = "warn"`、`unreachable_pub = "warn"`，以及 `clippy::all = "warn"`；所有成员通过 `[lints] workspace = true` 继承。
- 当前所有 crate 均 `publish = false`。
- 测试构成（阶段 14 基线，共 39 个测试套件 / 1458 passed / 0 failed / 4 ignored）：各 crate 的单元测试、阶段 1–14 的公共 API 契约测试、协议冻结向量、会话回放与假手机矩阵、GUI 探针（`probe_ui_actions`、`probe_linkspeed`）、更新校验/下载/安装脚本的单元与集成测试；`members_match_root_manifest`、`manifest_version_matches_dx_core` 等契约测试校验 `rust/Cargo.toml` 与 `xtask` 内的成员列表、版本是否一致。
- `dist/DroidExtend.apk` 是 `dx-device` 两个契约测试的 oracle：文件存在时会断言它的 versionCode/versionName，版本变更后先 `cargo xtask build apk` 再跑 `cargo test`，否则会对着旧 APK 失败。
- 本地 `cargo test` 在受限沙箱会话中需要把 `TEMP`/`TMP` 指向工作区内目录（如 `rust/target/test-tmp`）；`cargo xtask check` 已自动处理。

## 与发布流程 / CI 的关系

- **`xtask` 是唯一构建/版本/发布入口**（阶段 11 起）：Python 构建与发布脚本已移除；`cargo xtask release` 负责提交 + 标签 + 推送 + GitHub Release + 资产上传 + 校验表 + API 复核；beta 预发布正文顶部强制三行 `⚠️极度不建议更新该beta版`（`release` / `auto-release` 自动加，notes 文件里不要自带）；`cargo xtask auto-release` 编排 bump → fmt/clippy → `build apk` + `build exe` + `build installer` → `cargo test` → `xtask check` → 产物校验 → `release --prerelease` → API 复核。
- **3.2.0 发布命令**（从仓库根目录执行）：`cargo xtask release 3.2.0 --notes dist\notes-3.2.0.release.md --asset dist\Stage14-AcceptanceReport-zh.md --asset dist\Stage14-AcceptanceReport-en.md --asset dist\Stage14-Evidence-and-Release.zip --branch rust-rewrite`。发布前先构建并人工检查产物，`release` 不重建任何东西。
- **Rust CI**：`.github/workflows/rust.yml` 在 `push`/`pull_request` 且改动涉及 `rust/**` 或该工作流本身时运行（`windows-latest`），使用 `dtolnay/rust-toolchain@master` + `toolchain: 1.100.1` + `rustfmt, clippy`，依次执行 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets`（不加 `--offline`，干净 runner 需联网取依赖）、`dx-app --version/--help` 冒烟、`cargo run -p xtask -- version/check`。

## 阶段 14 文档与证据

- **阶段 14（3.2.0）**：验收报告 [阶段14-补齐五个缺失功能：程序内更新测速光标检测与USB驱动.md](../docs/阶段14-补齐五个缺失功能：程序内更新测速光标检测与USB驱动.md)｜[STAGE14_IN_APP_UPDATE_LINKSPEED_CURSOR_USB_DRIVER.en.md](../docs/STAGE14_IN_APP_UPDATE_LINKSPEED_CURSOR_USB_DRIVER.en.md)；证据目录 `../docs/evidence/stage14/`（GUI 探针 `probe_ui_actions_final` 19/19、`probe_linkspeed_final` 8/8、门禁、构建与哈希）；决策 ADR-016；发布说明 `../dist/notes-3.2.0.release.md`，证据与发布包 `../dist/Stage14-Evidence-and-Release.zip`。
- **阶段 13（3.1.0）**：验收报告 [阶段13-UAC自提权去窗口与日志两档.md](../docs/阶段13-UAC自提权去窗口与日志两档.md)｜[STAGE13_UAC_ELEVATION_WINDOWLESS_LOGS.en.md](../docs/STAGE13_UAC_ELEVATION_WINDOWLESS_LOGS.en.md)；证据目录 `../docs/evidence/stage13/`。
- **阶段 0–12**：验收报告（中英成对）与证据目录都在 `../docs/` 与 `../docs/evidence/` 下，本目录不复制内容，只引用；总索引见[根 README](../README.md) 的「阶段史」。

## 许可

与仓库其余部分一致，采用 MIT 许可（见 `../LICENSE`）。
