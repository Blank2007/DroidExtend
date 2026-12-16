# DroidExtend Rust 工作区（阶段 3：协议与会话管理）

<p align="center"><b>简体中文</b> · <a href="README.en.md">English</a></p>

> **阶段 3：协议与会话管理。** `dx-protocol` 已实现并覆盖全部 438 条冻结协议向量（DXS3/DXS2 握手、帧头/帧流、DXH1/DXP1/DXU1/DXL1/DXK1 上行、触控记录与输入队列、手机时钟/延迟/统计模型）；`dx-session` 已实现单写者 `StreamServer`（非阻塞、独立读写截止时间、H4 发送超时/慢客户端隔离）、显式会话状态机、`_keep_link` 自动重建 reverse、采集看门狗与统计；`dx-app` 新增 `proto` 与 `session` 子命令。阶段 3 已完成实现与真机验证（2026-12-16），并按用户指示于 2026-12-17 自动发布预发布 [v3.0.0-beta.4](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.4)（行为等同 2.4.9、不含后续阶段实现；`Rust CI` run `49840877062` success；待验收），验收报告见 [阶段3-协议与会话.md](../docs/阶段3-协议与会话.md)。发布流程**未替换**，Rust **仍未接入** `tools/release.py`；`tools/auto_release.py` 自动编排 beta 预发布并在正文顶部强制三行 beta 警告。阶段 2 已于 2026-12-16 验收并发布 [v3.0.0-beta.3](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.3)；旧版 2.4.9 仍是稳定发布版。

> 关联文档：[阶段 3 验收报告](../docs/阶段3-协议与会话.md)（英文：[STAGE3_PROTOCOL_AND_SESSION.en.md](../docs/STAGE3_PROTOCOL_AND_SESSION.en.md)）、[阶段 3 验证员报告](../docs/evidence/stage3/verifier-report.md)、[阶段 2 验收报告](../docs/阶段2-ADB与Android设备管理.md)（英文：[STAGE2_ADB_ANDROID_DEVICE_MANAGEMENT.en.md](../docs/STAGE2_ADB_ANDROID_DEVICE_MANAGEMENT.en.md)）、[阶段 1 验收报告](../docs/阶段1-工作区与应用骨架.md)（英文：[STAGE1_WORKSPACE_SKELETON.en.md](../docs/STAGE1_WORKSPACE_SKELETON.en.md)）、[阶段 0 验收报告](../docs/阶段0验收报告.md)、[Rust 迁移深度审计报告](../docs/Rust迁移深度审计报告.md)、[ADR](../docs/ADR.md)、[配置兼容冻结清单](../docs/配置兼容冻结清单.md)、[协议冻结清单](../docs/协议冻结清单.md)。

## 当前状态

- **版本**：工作区与 `host/version.py` 现为 `3.0.0-beta.4`（阶段 3 预发布备份；阶段 3 实现基线为 `3.0.0-beta.3`）。beta.4 仅版本标识变化，行为等同 2.4.9；`2.4.9` 仍是稳定发布版。
- **代码状态**：`dx-core` 的 8 个模块已实现（`settings`、`paths`、`log`、`clock`、`error`、`version`、`i18n`、`notify`）；`dx-protocol` 已实现（`error`/`video`/`frame`/`uplink`/`touch`/`clock`，含全部冻结向量测试）；`dx-device` 已实现；`dx-session` 已实现（`server`/`session`/`state`/`capture`/`replay`/`keep_link`/`watchdog`/`stats`/`note`）；`dx-app` 在 `device` 基础上新增 `proto` 与 `session` 子命令；`dx-media`/`dx-display`/`dx-input`/`dx-update`/`dx-shell` 5 个 crate 仍是阶段 0 的占位常量与 3 个单元测试，尚未实现功能。
- **配置 schema v1**：47 个已知键 = 冻结的 44 键 + `schema_version`（=1）+ `theme`（默认 `auto`）+ `auto_extra`（默认 `""`）；保留未知键；高版本 schema 只读且拒绝保存；损坏文件隔离为 `settings.json.corrupt-<unix_ms>`，并可恢复/拒绝 `.bak`；保存前备份旧有效文件；canonical JSON（UTF-8 无 BOM、LF、2 空格、键排序、无尾换行）；进程内按路径加锁 + 同目录临时文件 fsync + 原子替换。
- **旧数据迁移**：`data_dir.txt` 指针迁移仅在全部复制/跳过成功且无错误时删除指针，失败保留指针；旧 TEMP 只清理已知 4 项；`~/.droidextend/settings.json` 迁移保留旧文件且不覆盖目标。
- **依赖**：`dx-core` 使用 `serde = 1`（derive）与 `serde_json = 1`；`dx-device` 使用 `miniz_oxide = 0.8.9`（`default-features = false`、`features = ["with-alloc"]`；传递 `adler2` 2.0.1）用于 APK manifest DEFLATE；`dx-protocol`、`dx-session`、`dx-app`、`xtask` 零外部依赖（`dx-protocol` 只依赖 `dx-core`），阶段 3 **未新增任何依赖**；不采用 Tokio/crossbeam/parking_lot，全部用 `std` 线程、`sync_channel`、`Mutex`/`Condvar` 与 `TcpListener`（ADR-001）。`Cargo.lock` 已入库并固定依赖版本（阶段 3 bump 后 4180 B）。
- **工具链**：`rust-toolchain.toml` 固定 `channel = "1.100.1"`、`profile = "minimal"`、`components = ["rustfmt", "clippy"]`（x86_64-pc-windows-msvc）；`rust-version = "1.74"` 仅表示最低声明。CI 与本地使用同一固定工具链。
- **验证状态**（2026-12-16，Windows，`cargo`/`rustc` 1.100.1）：`cargo test --workspace --all-targets --offline` **873 passed / 0 failed / 0 ignored（33 套件）**；`cargo xtask check` **33 suites; 873 passed; 0 failed; PASS**；`cargo fmt --all -- --check` 与 `cargo clippy --workspace --all-targets --offline -- -D warnings` 通过；阶段 3 测试期 `dx-app` release 构建 1,719,808 字节（SHA256 `0D4BC63CC60E827E5FD67582CC81385D15B26EFC26A61649DE82AF4E688D21B3`，真机/假手机矩阵用），最终 `3.0.0-beta.4` 发布构建 **1,716,224 字节**，SHA256 `8BDA79DC5BF461BF2F89C6D99FBD0B2FC52C145731E569AFF1961DB30ADA8AF7`。Python 全量 **259 测试通过**（207 原有 + 13 阶段 1 互操作 + 21 阶段 2 互操作 + 22 阶段 3 会话互操作 + 9 发布脚本测试）。真机（24091RPADC，d1de99c4，旧 2.4.9 APK vc65）：34s 会话—首连 60/60 fps·17 ms，删除 reverse + 强停 App 后 keep-link 自动重建 reverse、App 重连、恢复 60/60 fps·15 ms，`dropped=0`；假手机 9/9 场景通过；旧 Python 逐字节握手对拍一致；详见[阶段 3 验收报告](../docs/阶段3-协议与会话.md) §3。阶段 2 预发布构建（3.0.0-beta.3）：`dx-app` 1,099,776 字节 SHA256 `BB06BED9…92D2B`、APK 153,891 字节 `5D332F45…D5E7`、Setup 41,523,762 字节 `6C9C7F68…466E`；旧 2.4.9 可启动且安装文件哈希未变；阶段 1 GitHub Actions `Rust CI` 在 `0d7c79b` 上通过（run 49573075000），beta.3 远端 CI 结果见 `docs/evidence/stage2/`；beta.4 远端 CI（run `49840877062` 在 `e327452` 上 success）见 `docs/evidence/stage3/github-actions-rust-ci-e327452.json`。
- **`Cargo.lock`**：未加入 `.gitignore`（工作区包含二进制 crate），随本阶段提交。
- **文档语言**：遵循根目录 `../AGENTS.md` 的双语要求，本目录文档以 `README.md`（中文）与 `README.en.md`（英文）成对维护。

## 目录职责

成员与职责依据审计报告 §7.2（`../docs/Rust迁移深度审计报告.md:425-439` / `../docs/RUST_AUDIT.en.md:427-441`），工作区内部依赖按 §7.3 的 DAG（`../docs/Rust迁移深度审计报告.md:441-469` / `../docs/RUST_AUDIT.en.md:443-471`）。阶段 3 中 `dx-core`、`dx-protocol`、`dx-device`、`dx-session` 与 `dx-app` 已实现下表相关职责；其余运行时 crate 仍是占位常量，下表的“职责”是目标范围（括号内是规划阶段）。

| 成员 | 职责（后续阶段目标） | 工作区内依赖 |
| --- | --- | --- |
| `dx-core` | 配置 schema、版本与迁移、路径与数据目录、日志、时钟、错误类型、版本/i18n、通知类型；保留全部 44 个配置键（**阶段 1 已实现**） | 无
| `dx-protocol` | DXS3 视频头，DXH1/DXP1/DXU1/DXL1/DXK1 载荷格式，9 字节触控记录 `<BHHI>`，时钟漂移辅助与测试向量（**阶段 3 已实现**；覆盖 438 条冻结向量，不做注入与网络） | `dx-core` |
| `dx-device` | ADB 子进程封装（超时/取消/终止）、设备发现、方向与物理尺寸、reverse 管理、APK 版本/安装/更新确认、USB/HDC 诊断；`AdbTransport` 可注入（**阶段 2 已实现**；仅维护自有端口、APK 解析安全上限、`miniz_oxide`） | `dx-core` |
| `dx-display` | Win32 显示控制（CCD/DEVMODE/模式/拓扑/DPI）、虚拟显示器驱动状态/安装/卸载/启停/模式 XML/重载/重启、修复、自愈、`--fix-display` 后端；MttVDD 归属识别、模式表上限 90、关停 2 秒预算（阶段 4） | `dx-core` |
| `dx-media` | `DroidCapture.exe` / `ffmpeg` 子进程管理、参数、Annex-B/长度前缀读取、有界队列 ≤6 与背压、每 AU 时间戳、IDR 请求、崩溃重启/降级、编码器探测选择；未来 `CaptureBackend` trait；保留 C++ sidecar 与 ffmpeg（阶段 5） | `dx-core` |
| `dx-input` | 27184 端口监听、单活动连接、9 字节成帧、MOVE 折叠、手势/双击状态机、`MouseInjector` trait + Win32 `SendInput`、DPI/物理桌面映射、看门狗/卡键释放、带类型的 NOTICE（阶段 6） | `dx-protocol`、`dx-core` |
| `dx-session` | 状态机 Idle/Starting/Streaming/Stopping、StreamServer（accept/握手/单写者/上行/超时/背压）、pump、`_keep_link`、采集看门狗、显示/设备编排、时钟/恢复、可取消（**阶段 3 已实现**会话部分：StreamServer、状态机、keep-link、watchdog、Replay 采集源；显示/设备/真实采集在后续阶段接入） | `dx-protocol`、`dx-device`、`dx-display`、`dx-media`、`dx-input`、`dx-core` |
| `dx-update` | GitHub Releases 查询、预发布排序、资产选择、SHA-256/大小/MZ/白名单校验、下载取消/进度、签名（待定）、`apply_update` 启动与结果回执、`update_dir` 策略、旧版本兼容；保留 `DroidExtend-Setup-*.exe` 资产名与 `/releases/latest` 响应兼容；保留 Inno 安装器；`--dry-run` 无副作用 | `dx-core` |
| `dx-shell` | Win32 窗口/消息循环、WebView2 环境与控制器、内嵌 HTML 前端加载、pywebview 兼容层或 Rust IPC、标题栏/DPI/主题、托盘、单实例、关闭/退出/关停钩子、类型化 Bridge 命令、启动日志、WebView2 检测、`--minimized`/`--stream` 由 app 组合；保持 HTML/CSS/JS 不变（阶段 7） | `dx-core`、`dx-session`、`dx-update` |
| `dx-app` | 入口与参数解析（`--fix-display`、`--minimized`、`--stream`）、启动顺序、组合根、轻量 `--fix-display` 二进制（不加载 WebView2/CLR）、日志/异常兜底；单实例在重型初始化之前。**阶段 1 提供最小 CLI；阶段 2 新增 `device`；阶段 3 新增 `proto` 与 `session`（replay 会话、JSON 摘要、退出码/日志）** | `dx-core`、`dx-device`、`dx-display`、`dx-session`、`dx-shell`、`dx-update` |
| `xtask` | 工作区自动化：`version` 与 `check`（阶段 3 已更新为 stage 3 语义）；后续 `build`/`release`/`provision` 等（阶段 9 替换 `tools/release.py`、`android/build.py`、`provision2.py`，保留 PowerShell/bat 驱动、Inno 与 Android 工具链） | `dx-core`（仅版本/阶段常量）、外部命令 |

依赖方向：`dx-app -> dx-shell -> dx-session -> {dx-protocol, dx-media, dx-device, dx-display, dx-input} -> dx-core`，无循环依赖；`dx-display` 不依赖 `dx-session`，`dx-media` 不依赖 `dx-display`，`dx-input` 不依赖 `dx-media`。`xtask` 只依赖 `dx-core` 以复用版本与阶段常量，不链接任何运行时 UI/采集 crate。

风险提示（后续阶段实现时须遵守，详见审计报告）：`dx-shell` 承载 WebView2 COM 与前端兼容层，`dx-update` 保留 Inno 安装器与资产命名兼容，`dx-app` 的单实例检查必须先于重型初始化。

## 命令

以下命令均在 `rust/` 目录内执行（Windows PowerShell 示例）：

```powershell
cd rust
<# 1) 工作区版本、当前阶段、阶段摘要与成员列表 #>
cargo xtask version
cargo run -p xtask -- version     # 与上面等价，不依赖别名

<# 2) 运行全部测试并输出汇总（内部调用 cargo test --workspace --offline --no-fail-fast） #>
cargo xtask check
cargo run -p xtask -- check

<# 3) 直接运行测试（不经过 xtask） #>
cargo test --workspace --all-targets --offline

<# 4) 最小程序 dx-app #>
cargo run -p dx-app -- --version
cargo run -p dx-app -- --help

<# 4b) 阶段 2：设备子命令（调用 adb；不读写设置/日志/数据目录） #>
cargo run -p dx-app -- device help
cargo run -p dx-app -- device devices --json
cargo run -p dx-app -- device probe --serial d1de99c4
cargo run -p dx-app -- device diagnose

<# 4c) 阶段 3：协议与回放会话（replay 不触发真实采集/显示） #>
cargo run -p dx-app -- proto help
cargo run -p dx-app -- proto header --width 1920 --height 1080 --fps 60 --note "NVENC VBR Q20 · 40Mbps" --stamp 1000000
cargo run -p dx-app -- session run --replay tests/fixtures/stage3/replay-320x180-2s.h264 --fps 60 --duration 8 --json

<# 5) 查看 xtask 帮助 #>
cargo xtask help

<# CI（.github/workflows/rust.yml）中同样执行的检查 #>
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
```

`cargo xtask` 别名定义在 `.cargo/config.toml` 中（`[alias] xtask = "run --package xtask --"`），仅在 `rust/` 目录及其子目录内生效。

### `dx-app` 最小程序、`device`、`proto` 与 `session` 子命令

`dx-app` 在阶段 1 是最小可执行程序（加载/迁移/保存设置 + 日志 + 报告）；阶段 2 增加 `device` 子命令（ADB/设备/APK/reverse/prepare/只读诊断）；阶段 3 增加 `proto`（协议编解码/解析）与 `session`（Replay 会话）。它仍不负责投屏 UI/真实采集注入，也不读写设置/日志/数据目录（设备与协议路径）。常用形态：

```powershell
<# 版本与帮助（不读写数据） #>
dx-app.exe --version
dx-app.exe --help

<# 显式数据目录：加载（不自动保存，除非加 --save） #>
dx-app.exe --json --data-dir D:/tmp/dx-demo --save

<# 把旧 44 键配置迁移到 schema v1 并保存（生成 .bak） #>
dx-app.exe --json --data-dir D:/tmp/dx-demo --legacy-settings old-settings.json --save

<# 默认启动：旧指针迁移 -> 旧 TEMP 清理 -> ~/.droidextend 迁移 -> 加载 -> 日志 -> 缺省时自动保存 #>
dx-app.exe --json --no-migrate
```

- 退出码：`0` 成功；`1` 运行错误（如数据目录是普通文件、对只读高版本设置 `--save`）；`2` 用法错误。出错时不修改目标文件。
- `--config PATH` 指定设置文件；`--legacy-settings PATH` 指定待迁移旧文件；`--log PATH`/`--no-log` 控制日志；`--migrate-legacy`/`--migrate-old-data`/`--no-migrate` 控制隐式迁移（`--no-migrate` 与 `--migrate-*` 同用是用法错误）。
- 默认日志路径：`--log` > `--data-dir/DroidExtend.log` > `--config` 同目录的 `DroidExtend.log` > 解析器日志路径；日志时间戳为 **UTC**（与旧 Python 本地时间不同，见验收报告 §4.5）。
- 在 DSH 这类沙箱会话中，工作区内 exe 无法写工作区外路径（`os error 5`）；做真实场景时把 release 版 `dx-app.exe` 复制到工作区外（如 `D:/probe_test/stage1_real/`）再运行。

#### `dx-app device`（阶段 2）

```powershell
<# 只读矩阵 #>
dx-app.exe device adb-version --json
dx-app.exe device devices --json
dx-app.exe device probe --serial d1de99c4 --json
dx-app.exe device info --serial d1de99c4 --json
dx-app.exe device screen --serial d1de99c4 --json
dx-app.exe device reverse --list --json
dx-app.exe device apk-version --apk dist/DroidExtend.apk --json
dx-app.exe device apk-plan --serial d1de99c4 --no-reinstall --json
dx-app.exe device diagnose --json

<# 建立自有 reverse（27183/27184）→ 检查/安装 APK → 启动 App #>
dx-app.exe device prepare --serial d1de99c4 --no-reinstall --answer-update yes

<# 只删除自有端口，不影响其它程序的 reverse #>
dx-app.exe device reverse --remove-own --serial d1de99c4 --json
```

- 子命令、共享参数与退出码见 `docs/evidence/stage2/dx-app-device-help.txt`（`dx-app device --help` 同内容）；退出码 `0` 成功、`1` 运行时/设备错误、`2` 用法错误；`--json` 时 stdout 仅 JSON。
- `reverse` 只增删自有端口 `27183`/`27184`，不再像旧版那样清空全部 reverse；`prepare` 顺序为 reverse → APK 检查/安装（更新询问由 `--answer-update` 决定）→ 可选启动；`diagnose` 只读且不结束进程、不装驱动、不改配置。
- 真机验证（24091RPADC，d1de99c4）与旧 Python 对拍 9/9、升级/恢复、R-1..R-17 矩阵见[阶段 2 验收报告](../docs/阶段2-ADB与Android设备管理.md)。
- 设备路径不写设置/日志/数据目录；真实运行同样建议把 release exe 复制到工作区外。

#### `dx-app proto`（阶段 3）

纯协议子命令：`header`、`parse-header`、`frame-header`、`parse-frame-header`、`encode-frame`、`decode-stream`、`stats`、`hello`、`touch`、`parse-touch`、`decode-scroll`、`help`。用于与旧 Python 协议代码逐字节对拍；不联网、不调用 adb、不读写设置。`--json` 时 stdout 仅 JSON。

```powershell
dx-app.exe proto help
dx-app.exe proto header --width 1920 --height 1080 --fps 60 --note "NVENC VBR Q20 · 40Mbps" --stamp 9816042311 --json
dx-app.exe proto parse-header --hex 4458533300000780000004380000003c0000000000000000 --json
dx-app.exe proto stats --line "DXU1 120 120 24000 14" --json
```

#### `dx-app session`（阶段 3）

启动一个真实 loopback `StreamServer` 会话并用 Replay 源回放 Annex-B 文件（阶段 3 不接真实采集/显示/VDD；阶段 5 接入采集，阶段 7 接入 UI/编排）。常用选项：`--replay FILE`、`--fps`、`--width`、`--height`、`--port`、`--duration`、`--loop/--no-loop`、`--stall-after`、`--die-after`、`--encoder`、`--rate-control`、`--quality`、`--bitrate`、`--note`、`--match-phone`、`--keep-link/--no-keep-link`、`--ensure-reverse`、`--launch`、`--serial`、`--adb`、`--root`、`--force-stop-on-exit`、`--keep-app`、`--log/--no-log`、`--quiet`、`--json`。退出码 `0` 正常结束、`1` 运行错误、`2` 用法错误。

```powershell
dx-app.exe session help
dx-app.exe session run --replay tests/fixtures/stage3/replay-320x180-2s.h264 --fps 60 --duration 8 --json --no-log
dx-app.exe session run --replay tests/fixtures/stage3/replay-320x180-2s.h264 --fps 60 --duration 28 --json --quiet --keep-link --ensure-reverse --launch --keep-app --serial d1de99c4 --adb tools/platform-tools/adb.exe
```

- `session run --json` 的 `summary` 包含 `frames_sent`/`bytes_sent`/`clients_total`/`reconnects`/`dropped`/`link`/`events`/`stop_ms` 等；`--no-log` 关闭全部日志输出但 `summary.logs` 仍记录；`--quiet` 只静默 stderr、`--log` 文件照写。
- 真机（24091RPADC，旧 2.4.9 APK vc65）与假手机 9 场景、旧 Python 逐字节对拍见[阶段 3 验收报告](../docs/阶段3-协议与会话.md) §3。

### `xtask version`

读取 `Cargo.toml` 的 `[workspace.package].version`，与编译进 `dx-core` 的 `VERSION` 比对；不一致时报错并返回退出码 2（重新执行命令会触发重建）。输出示例：

```text
DroidExtend workspace
  version : 3.0.0-beta.4
  stage   : 3 (protocol-and-session)
  summary : Stage 3: protocol and session; dx-protocol ports the frozen DXS3/DXS2 handshake, frame headers, uplink parsing, phone clock, latency and touch/input models against all test vectors, and dx-session implements the single-writer stream server with independent read/write timeouts, the explicit session state machine, keep-link reconnection, capture watchdog and a dx-app session/proto CLI for verification; the release pipeline is untouched.
  members : 11 (dx-core, dx-protocol, dx-media, dx-display, dx-device, dx-input, dx-session, dx-update, dx-shell, dx-app, xtask)
```

（2026-12-16 使用 `cargo` 1.100.1 实测输出。）

### `xtask check`

- 执行 `cargo test --workspace --offline --no-fail-fast`：不联网，失败后仍继续跑完其余测试目标。
- 先原样回显 cargo 的 stdout/stderr，再输出按测试套件汇总的表格（列：`suite` / `result` / `passed` / `failed` / `ignored`）与 `TOTAL` 行，最后一行是 `Result: PASS` 或 `Result: FAILED` 及明细。
- 套件名解析自 stderr 的 `Running unittests <path> (target/debug/deps/<target>-<hash>.exe)` 与 `Doc-tests <crate>` 行（Windows 下路径分隔符会统一成 `/`）；结果解析自 stdout 的 `test result: ok/FAILED. N passed; M failed; K ignored; ...` 行。有套件行但缺少对应结果时标记为 `NO RESULT` 并判失败。
- 退出码：`0` = 全部通过且 cargo 退出码为 0；cargo 本身失败时沿用 cargo 的退出码（测试失败通常为 `101`）；`2` = 用法错误、缺少 `Cargo.toml` 或无法启动 cargo；cargo 退出码为 0 但某套件缺少结果时返回 `1`。
- 子进程 `cargo test` 的 `TMP`/`TEMP` 指向工作区内的 `target/xtask-tmp`（目录自动创建，位于已忽略的 `target/` 下），这样 doc-test 的 rustdoc 临时目录不依赖用户共享临时目录。
- 已知限制：汇总按顺序配对套件行与结果行；在 `--no-fail-fast` 下若某个测试目标编译失败而根本不产生 `Running` 行，表格不会列出该目标，只能从 cargo 原始输出和退出码看出失败。后续阶段再完善。

### 测试与 lint 约定

- 工作区统一 lint（`[workspace.lints]`）：`unsafe_code = "deny"`、`unused_must_use = "deny"`、`missing_docs = "warn"`、`rust_2018_idioms = "warn"`、`unreachable_pub = "warn"`，以及 `clippy::all = "warn"`；所有成员通过 `[lints] workspace = true` 继承。
- 当前所有 crate 均 `publish = false`。
- 测试构成（共 873）：`dx-core` 单元 132（settings 36、paths 35、log 10、version 11、i18n 14、notify 10、error 5、clock 6、lib 5）、阶段 1 公共 API 契约 48、`dx-device` 单元 252、阶段 2 契约 74、`dx-protocol` 单元 3 + 阶段 3 契约 53 + 冻结向量 55（video 9、uplink 8、touch 20、clock 18）、`dx-session` 单元 75 + server_loopback 17 + session_behavior 6 + 阶段 3 契约 59、`dx-app` 59 lib + 9 stage3_cli、`xtask` 16、其余 5 个骨架 crate 各 3（15）。另有 `tests/test_rust_settings_interop.py` 13 个、`tests/test_rust_device_interop.py` 21 个、`tests/test_rust_session_interop.py` 22 个 Rust/Python 互操作测试（无 `dx-app.exe` 时 skip），以及 `tests/test_release_notes.py` 9 个发布说明/警告测试。Python 共 259 tests。
- `xtask` 自身有 16 个单元测试；`members_match_root_manifest` 与 `manifest_version_matches_dx_core` 会校验 `rust/Cargo.toml` 与 `xtask` 内的成员列表、版本是否一致。
- 本地 `cargo test` 在受限沙箱会话中需要把 `TEMP`/`TMP` 指向工作区内目录（如 `rust/target/test-tmp`），原因见验收报告 §3.8。

## 与发布流程 / CI 的关系

- **未接入现有发布流程**：`tools/release.py` 仍从 `host/version.py` 读取 `APP_VERSION`（当前 `3.0.0-beta.4`），同步写入 `tools/installer/DroidExtend.iss`，再构建 APK/exe/安装包、打标签、创建 GitHub Release 并上传资产。阶段 1–3 主体未修改 `tools/release.py`、`host/`、`android/` 或 `.github/workflows/ci.yml`；阶段 2 验收后为用户 m53737 增加：`tools/release.py` 对 beta 正文强制前置三行 `⚠️极度不建议更新该beta版`，新增 `tools/auto_release.py` 一键编排 bump/门禁/构建/发布/校验（`--next` 取下一 beta 版本、`--dry-run` 仅计划），仍由 `tools/release.py` 唯一执行提交与发布；阶段 3 按用户 m54231 完成后由 `auto_release` 自动发布 beta.4；Rust 仍不接入发布。
- **Rust CI 匹配固定工具链**：`.github/workflows/rust.yml` 在 `push`/`pull_request` 且改动涉及 `rust/**` 或该工作流本身时运行（`windows-latest`），使用 `dtolnay/rust-toolchain@master` + `toolchain: 1.100.1` + `rustfmt, clippy`，依次执行 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets`（不加 `--offline`，干净 runner 需联网取 serde）、`dx-app --version/--help` 冒烟、`cargo run -p xtask -- version/check`。原有 `../.github/workflows/ci.yml` 不变。
- **分阶段计划**（审计报告 §9.1）：阶段 1 完成 `dx-core` 与最小 `dx-app`；阶段 2–8 按 `dx-device` → `dx-protocol`/`dx-session` → `dx-display` → `dx-media` → `dx-input` → `dx-shell` → `dx-update`/`dx-app` 的顺序迁移；阶段 9 由 `xtask` 替换 `tools/release.py`、`android/build.py`、`provision2.py`（旧 `release.py` 保留为回退）；阶段 10 删除 Python 实现。
- **阶段文档**：阶段 0 基线/冻结文档、阶段 1、2、3 报告均在 `../docs/`；本目录不复制内容，只引用。

## 阶段 1–3 文档与证据

- **阶段 3**：验收报告 [阶段3-协议与会话.md](../docs/阶段3-协议与会话.md)｜[STAGE3_PROTOCOL_AND_SESSION.en.md](../docs/STAGE3_PROTOCOL_AND_SESSION.en.md)（已完成；2026-12-17 自动发布，待验收；CI run `49840877062` success）；验证员报告 [docs/evidence/stage3/verifier-report.md](../docs/evidence/stage3/verifier-report.md)；证据目录 `../docs/evidence/stage3/`（438 向量对拍、假手机 9 场景、34s 真机重连、旧 Python 握手对拍、验证员报告、构建/门禁、预发布冒烟）；阶段 tag `stage3-protocol-session` → `7526988`（已推送）；预发布备份 [v3.0.0-beta.4](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.4)（prerelease，行为等同 2.4.9，不含阶段 4+）。
- **阶段 2**：验收报告 [阶段2-ADB与Android设备管理.md](../docs/阶段2-ADB与Android设备管理.md)｜[STAGE2_ADB_ANDROID_DEVICE_MANAGEMENT.en.md](../docs/STAGE2_ADB_ANDROID_DEVICE_MANAGEMENT.en.md)（已验收 2026-12-16）；验证员报告 [docs/evidence/stage2/verifier-report.md](../docs/evidence/stage2/verifier-report.md)；证据目录 `../docs/evidence/stage2/`（真机只读/prepare/逆向/负向矩阵、旧 Python 对拍、验证员报告、构建信息、门禁、预发布冒烟与校验）；阶段 tag `stage2-device` → `324bef9`（已推送）；预发布备份 [v3.0.0-beta.3](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.3)（prerelease，行为等同 2.4.9，不含阶段 3+）。
- 验收报告：[阶段 1 验收报告](../docs/阶段1-工作区与应用骨架.md)｜[STAGE1_WORKSPACE_SKELETON.en.md](../docs/STAGE1_WORKSPACE_SKELETON.en.md)（已验收）。
- 验证员报告：[verifier-report.md](../docs/evidence/stage1/verifier-report.md)（独立契约/互操作测试与 ADR 核对）。
- 证据目录：`../docs/evidence/stage1/`（真实配置迁移、旧 Python 互操作、9 个真实场景、旧 2.4.9 启动冒烟、门禁汇总）。
- 阶段 tag：`stage1-workspace-skeleton` → `d96fb39`（已推送），基线 `3636bb4`；预发布备份：[v3.0.0-beta.2](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.2)（prerelease，行为等同 2.4.9，不含阶段 2 实现）。阶段 2：`stage2-device` → `324bef9`（已推送）；预发布备份 [v3.0.0-beta.3](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.3)。

## 许可

与仓库其余部分一致，采用 MIT 许可（见 `../LICENSE`）。
