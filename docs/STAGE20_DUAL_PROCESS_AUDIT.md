# 阶段 20 阶段 0：双进程拆分仓库审计、ADR 与基准报告

> 依据：`DroidExtend_双进程拆分与接口设计_阶段任务_v2.txt`（修订版 v2）。英文版：[STAGE20_DUAL_PROCESS_AUDIT.en.md](STAGE20_DUAL_PROCESS_AUDIT.en.md)。
> 审计基线：`main` @ `35c50ca`（v3.3.2，2026-12-23）。本阶段不修改业务代码，只新增本报告、英文版、ADR 与 `tools/bench/bench.ps1`，以及 `docs/bench/stage20/` 下的原始基准数据。

## 1. 范围与方法

- 逐项核对 v2 §0.1 的现状描述：workspace 成员、各 `Cargo.toml` 依赖、入口与模块、`gui.rs` 对业务 crate 的直接调用（带行号）、`dx-shell` 的使用点、Bridge 命令与字段清单。
- 梳理外部进程（ADB、FFmpeg、DroidCapture、VDD/PNP 工具、PowerShell、安装器）的启动点与资源所有权。
- 核对权限、自启动计划任务、单实例、托盘/通知、更新与安装包流程。
- 核对现有测试、CI、构建与发布链；记录拆分后必须保持的契约。
- 按 D8 采集拆分前基准并入库脚本；原始数据保存在 `docs/bench/stage20/`。
- 方法：`git grep` / PowerShell 只读扫描、`cargo test --offline --workspace`、`tools/bench/bench.ps1` 实测。所有行号以 `35c50ca` 的 `rust/dx-app/src/cli/gui.rs`（5592 行）与同提交其他文件为准。

## 2. 现状核对（对 v2 §0.1 的修订）

| 项目 | v2 描述 | 实测（`35c50ca`） |
| --- | --- | --- |
| workspace 成员 | 11 个 | 一致：dx-core、dx-protocol、dx-media、dx-display、dx-device、dx-input、dx-session、dx-update、dx-shell、dx-app、xtask |
| `dx-protocol` 语义 | PC↔Android 线协议 | 一致（clock/touch/uplink/video/frame）；未混用 |
| `gui.rs` 行数 | 5298 行 | **5592 行**（3.3.2 公告功能新增约 300 行） |
| `gui.rs` 业务引用计数 | display×12、core×10、device×9、session×8、update×6、media×5、input×2、protocol×1 | 按“词边界整 token 匹配（含 `use` 行）”复核：core 10、device 9、display 12、session 8、update **31**、media 5、input 2、protocol 1、shell 8、app 1；update 的增量几乎都来自公告功能 |
| 权限 | `rust/dx-app/src/win.rs:410` 使用 `ShellExecuteW "runas"` 自提权 | 一致；入口在 `rust/dx-app/src/cli.rs:841 elevate_early`，`--no-elevate` 或 `DX_NO_ELEVATE=1` 可跳过（测试/预览用） |
| 依赖风格 | 无 tokio/async-std/smol/futures、无 windows crate | 一致；`rust/Cargo.toml` 仅外部依赖 serde/serde_json、miniz_oxide、sha2、url、tao、wry |
| `dx-shell` 依赖 | dx-core、dx-session、dx-update | **`Cargo.toml` 声明了 dx-session、dx-update、dx-core，但 `dx-shell/src` 源码零引用**（只用 serde_json、tao、wry）→ D10 的去除只是改 `Cargo.toml` |
| 通知修复 | GUI 以 Explorer 令牌启动隐藏子命令 `notify` 弹托盘气球 | 一致：`win.rs` 的 `spawn_notify_helper` → `DroidExtend.exe notify --title --body`；DX 非管理员路径走 `dx-shell` 托盘气球 |
| **新发现：DroidCapture.exe** | 未提及 | 当前唯一的业务子进程：`DroidExtend.exe → DroidCapture.exe`（`tools/native/DroidCapture.cpp`，76,627 B；exe 221,696 B；由 `dx-media/src/capture.rs` 启动，控制台由 conhost 宿主）。实测投屏会话进程树含 DroidExtend、DroidCapture、conhost、msedgewebview2 |
| 视频路径 | FFmpeg 采集/编码 → adb reverse → 手机端 | 修正：native 路径的采集/编码实际由 **DroidCapture.exe** 完成；FFmpeg 子进程（`dx-media/src/ffmpeg.rs:732`）用于软件编码/备用路径。UI 无实时预览；只接收状态与指标 |
| 自启动 | 计划任务运行 `DroidExtend.exe gui --minimized --stream` | 一致；`schtasks` 调用点：`gui.rs:1672`、`:1723`、`:2548` |
| 单实例 | — | `dx-shell/src/single.rs:11` 命名对象 `Local\DroidExtend.SingleInstance`；`DX_INSTANCE_SUFFIX` 环境变量可加后缀（`:24`），用于并行实例（预览/基准） |
| 版本 | v3.3.1（main @ 7e57cc9） | 当前 **v3.3.2**（`35c50ca`）；协议 Crate 尚未创建 |

## 3. Crate 依赖关系（实测自各 `Cargo.toml`）

```text
dx-app  → dx-shell, dx-session, dx-media, dx-input, dx-update, dx-display, dx-device, dx-protocol, dx-core
dx-shell→ dx-session*, dx-update*, dx-core*, serde_json, tao, wry        (* 源码零引用)
dx-session → dx-protocol, dx-device, dx-display, dx-media, dx-input, dx-core
dx-update  → dx-core, dx-device, sha2, url
dx-display → dx-core
dx-device  → dx-core
dx-media   → dx-core
dx-input   → dx-protocol, dx-core
dx-protocol→ dx-core
dx-core    → serde, serde_json
xtask      → dx-core, serde_json
```

- 现有依赖方向是“UI 壳和编排都在 dx-app / dx-shell，业务 crate 在下面”。`dx-app/gui.rs` 直接持有 Orchestration（会话、显示、更新、公告、诊断），`dx-shell` 只提供窗口/WebView2/托盘/单实例/关闭状态机与 Bridge 纯逻辑。
- 拆分目标（阶段 1 细化）：`dx-shell`/`dx-app` 仅依赖 `dx-engine-protocol` + `dx-ipc` client；`dx-engine` 依赖业务 crate + 协议 + ipc server；`dx-shell` 去掉 dx-session/dx-update/dx-core（实测为零引用，成本低）。

## 4. `dx-app/src/cli/gui.rs` 业务调用清单（行号以 `35c50ca` 为准）

`use` 导入（L21–L54）：`dx_core`（clock、i18n、log、notify::NotifyKind、paths、serde_json、settings、VERSION）；`dx_device`（adb、apk、devices、diagnose、messages、prepare、transport::CancelToken、常量）；`dx_display`（ownership、types、DisplayBackend、selfheal、repair）；`dx_input`（auth::AuthMode、InjectMode）；`dx_media`（CaptureRect、MediaLog 等）；`dx_protocol::touch::ScreenRect`；`dx_session`（capture、keep_link、media_source、note、server、session、state、LogSink）。

含 crate 路径的直接调用（`crate::` 形式）与所属函数：

| 行号 | 调用 | 所属函数 / 位置 |
| --- | --- | --- |
| 455、459、529 | `dx_update::announce::Item` / `State` 字段与默认值 | `Inner`、`Shared::new` |
| 957–958 | `dx_update::announce::load_cached_items` / `read_state` | `GuiBackend::new` |
| 1070 | `dx_display::selfheal::check_last_run` | `start_background` |
| 1282–1440 | `dx_update::announce::{now_unix_secs, CHECK_INTERVAL_SECS, today_utc, visible, localized, mark_read, save_state, …}` | 公告相关方法（自动/周期检查、已读、通知、快照） |
| 1546、1573 | `dx_update::RELEASES_URL`、`dx_update::update_dir` | `start_install_update` |
| 3032–3094 | `dx_media::CaptureRect` | `apply_display` 及采集参数装配 |
| 3163 | `dx_display::selfheal::write_marker` | 投屏启动（`start_worker` 附近） |
| 3213–3292 | `dx_session::LogSink` 等 | `spawn_session_monitor` |
| 3322–3439 | `dx_media::MediaLog`、`dx_session::{SessionConfig, SessionDeps, SessionHandle, …}`、`dx_device::adb::Adb`、`dx_display::DisplayBackend`、`MediaCaptureSource`、`AdbLinkManager` | `build_session` |
| 3494–3530 | `dx_display::repair::release_display`、`dx_display::selfheal::clear_marker` | `stop_blocking` |
| 3653、3666、3748 | `dx_update::check`、`dx_update::RELEASES_URL` | `task_check_update`、`report_check_failure` |
| 3756–3795 | `dx_update::announce::{fetch, now_unix_secs, today_utc, prune_seen, save_cache, save_state}` | `task_check_announcements` |
| 3803、3834、3854 | `dx_update::download`、`dx_update::run_installer` | `task_install_update` |
| 3983–3987 | `dx_device::diagnose` | `task_diagnose` |
| 4013–4017 | `dx_display::ownership::orphan_detach_targets` | `cleanup_orphans_inner` |
| 4107–4122 | 安装 APK 相关（`dx_device`、`adb`） | `task_install_apk` |
| 4538–4648 | `dx_display::repair::release_display`、`selfheal::{prepare_power_off, clear_marker}`、`dx_device::reverse::DEFAULT_REVERSE_MAPPINGS` | `shutdown` |
| 4836–4837 | `dx_core::STAGE` / `STAGE_NAME` | `gui_usage_text` |

经导入符号（非 `crate::` 前缀）进行业务调用的编排函数：`apply_display`（L3036）、`apply_bitrate_cap`（L687）、`build_session`（L3322）、`spawn_session_monitor`（L3213）、`stop_blocking`（L3494）、`auto_stream_worker`（L3538）、`probe_device_text`（L2910）、`refresh_driver_locked`（L2902）、`task_check_update`（L3653）、`task_check_announcements`（L3756）、`task_install_update`（L3803）、`task_diagnose`（L3983）、`task_install_apk`（L4107）、`cleanup_orphans_inner`（L4013）、`shutdown`（L4538）、`apply_display`、公告快照/通知方法（L1282–L1440）。这些就是阶段 4 迁入 Engine Service 的候选清单；`gui.rs` 其余部分主要是 Bridge 状态、设置表单、日志与 UI 文案。

## 5. UI 壳、Bridge 与前端

- `dx-shell/src`：`gui.rs` 886 行（Tao 窗口 + WebView2 宿主）、`bridge.rs` 1006 行（30 个 act 名称 + 33 个 set 字段白名单 + URL 前缀白名单）、`tray.rs` 699 行、`single.rs` 367 行、`close.rs` 318 行、`icon.rs` 303 行、`winhook.rs` 350 行、`theme.rs` 92 行、`assets.rs` 108 行、`shim.js` 75 行（把 `window.pywebview.api` 映射到 Bridge）。
- 当前 `ACT_NAMES: [&str; 30]`：set、start、stop、save_settings、log、open_url、open_dir、quit、installDriver、uninstallDriver、diagnose、linkspeed、cursorCheck、testNotify、checkUpdate、installUpdate、saveLog、doc、cleanupOrphans、vddOff、installUsbDriver、installApk、openDir、answer、privacy、acceptTerms、autoStream、resetSettings、checkAnnouncements、readAnnouncement。
- `SET_FIELD_NAMES: [&str; 33]`：res、w、h、hz、fps、bitrate、quality、posX、posY、autoStreamWait、encoder、rc、preset、backend、captureGpu、position、mode、theme、language、closeAction、vddOffMode、notify、drawMouse、touch、matchPhone、reinstallApk、autoStream、autostart、checkUpdates、checkPrerelease、logVerbose、checkAnnouncements、announceNotify。
- `HostBackend` trait 定义在 `dx-shell::bridge`，由 `dx-app::cli::gui::GuiBackend` 实现（`gui.rs:4461 act` 等）。前端快照/日志/事件通过 trait 回调；`gui.rs` 在 Tao 线程之外用工作线程 + 事件代理驱动 UI 更新。
- 职责判定：窗口生命周期、WebView2、标题栏、托盘、通知 helper、单实例激活、Bridge 与前端页面留在 UI；设备/Session/显示/媒体/输入/设置读写/更新/诊断迁到 Engine。

## 6. 外部进程与资源所有权清单

| 组件 | 启动 / 调用位置 | 现状所有者 | 拆分后归属 |
| --- | --- | --- | --- |
| adb | `dx-device/src/adb.rs`、`process.rs:189`（另有 `taskkill` `process.rs:246`） | dx-app 进程内 | Engine（DeviceService） |
| FFmpeg | `dx-media/src/ffmpeg.rs:732` | dx-app 进程内 | Engine（ProjectionService） |
| DroidCapture.exe | `dx-media/src/capture.rs:677`、`:1295`；源码 `tools/native/DroidCapture.cpp` | dx-app 的子进程 | Engine 的子进程（不经过 IPC） |
| 虚拟显示器 VDD / PNP | `dx-display/src/vdd.rs:312`、`selfheal.rs`、`repair.rs`、`ownership.rs`；`dx-app/src/cli/tools.rs:1133`、`:1537`（pnputil） | dx-app | Engine（DisplayService） |
| PowerShell 辅助 | `dx-device/src/powershell.rs:256`、`dx-update/src/install.rs:194` | dx-app | Engine |
| 安装器（更新） | `dx-update/src/install.rs`（`run_installer`、`cmd` sleeper `:482`）；`gui.rs:3854` | dx-app | Engine（UpdateService），安装器关闭两个进程 |
| 自提权 | `dx-app/src/win.rs:410`（`runas`）、`cli.rs:841` | dx-app 入口 | UI 入口；Engine 由 UI 以管理员身份启动（D2 方案 B） |
| 通知 helper | `dx-app/src/win.rs` `spawn_notify_helper`（`CreateProcessWithTokenW` `:373`）→ `DroidExtend.exe notify` | dx-app | 保留在 UI（`DroidExtend.exe` 仍带 notify 子命令） |
| 托盘图标 / 气球通知 | `dx-shell/src/tray.rs`、`dx-shell/src/gui.rs:682` | dx-shell（dx-app 调用） | 留 UI |
| 计划任务 | `gui.rs:1672/1723/2548`（`schtasks`） | dx-app | 仍由 UI 管理（Engine 由 UI 拉起） |
| 单实例命名对象 | `dx-shell/src/single.rs:11`、`:24`、`:86–95` | dx-app | UI 继续持有；Engine 新增每用户会话 mutex（D5） |
| WebView2 | `dx-shell/src/gui.rs`（wry） | dx-app | 留 UI |
| 手机侧 adb reverse 端口 | `dx-session`、`dx-input`（`HOST_PORT`/`INPUT_PORT` 常量在 `dx-device`） | dx-app 进程内 | Engine；UI 仅显示状态 |
| 设置 settings.json | `dx-core::settings`（`gui.rs:27` 直接 load/save） | dx-app | Engine 唯一写入（SettingsService，D4） |
| 日志 / 公告缓存 | `dx-core::log`、`dx-update::announce`（数据目录） | dx-app | 日志按进程分文件；公告/更新归 Engine |
| 窗口句柄 / GPU / 帧缓冲 | Tao 窗口句柄在 dx-shell；DroidCapture 的帧数据直接推给手机，不经过 dx-app | dx-app / DroidCapture | 窗口留 UI；帧缓冲留 Engine/DroidCapture，绝不跨 IPC（D7） |

## 7. 权限差异清单（D2 方案 B：UI 保持管理员，Engine 随 UI 提权）

1. 自启动：计划任务仍运行 `DroidExtend.exe gui --minimized --stream`，由 UI 以同一管理员令牌拉起 Engine；计划任务参数不变（阶段 8 再核对）。
2. 提权点：`cli.rs:841 elevate_early` 仍是唯一 UAC 入口；Engine 不再自行 `runas`，避免双 UAC。
3. 安装/更新：安装器需要同时结束 `DroidExtend.exe` 与 `DroidExtend.Engine.exe`；应用内更新先停 Session/Engine 再分离启动安装器（D6）。
4. 单实例：UI 沿用 `Local\DroidExtend.SingleInstance`；Engine 新增每用户会话命名 mutex（如 `Local\DroidExtend.Engine`）；管道名 `\\.\pipe\DroidExtend.Engine.<用户SID或会话标识>`。
5. 管道 ACL 与对端校验：仅当前用户；对端校验 PID + token SID（两者同为管理员，需实测中→高、高→中两个方向）。
6. 通知：helper 保留（Explorer 令牌）；拆分不影响 3.3.1 的修复逻辑。
7. 无 Job Object `KILL_ON_JOB_CLOSE`；Engine 不强杀。

## 8. 测试、构建、CI 与发布

- 测试（阶段 0 实测 `cargo test --offline --workspace`，`35c50ca`）：**39 个 suite，1508 passed，0 failed，4 ignored**；`rust/dx-app/tests` 4 个阶段测试文件（65 个测试函数）；`dx-shell` 无窗口测试 29 个（bridge/close/theme/assets）。
- CI：`.github/workflows/ci.yml`（guards：版本一致性、禁止写死开发机路径、PowerShell 语法检查；Android 编译与触摸测试）与 `rust.yml`（fmt/clippy/test，runner 使用英文 locale，GUI/CLI 测试要注意中文断言用 `DX_SYSTEM_LANG` 控制）。
- 构建：`cargo xtask build apk|exe|installer|all`、`cargo xtask set-version`、`cargo xtask verify-version`、`cargo xtask check`、`cargo xtask release`（发布步骤见 `AGENTS.md` 与发布检查清单）；安装器 `tools/installer/DroidExtend.iss`（Inno Setup 6.7.3）。
- 拆分后必须保持的契约：Bridge 的 30 个 act 名称与参数/返回结构、33 个 set 字段、快照 JSON 键、设置 schema（`KNOWN_KEYS` 50 个）、隐藏子命令 `notify`、`gui`/`session`/`doctor` 等 CLI 参数与输出、`DroidCapture.exe` 与 FFmpeg 部署路径、计划任务命令行、单实例激活、`verify-version` 的版本字面量清单、安装包与自动更新流程、公告功能。

## 9. 基准（D8）

- 脚本：`tools/bench/bench.ps1`（PowerShell 5.1+，无外部依赖，不写死开发机路径）。两种模式：`-TargetPid <pid>` 附着到正在运行的实例；`-Launch` 把 exe 复制到仓库外临时目录并以 `--no-elevate` 启动（可带 `-SeedSettings` 种子配置），测量窗口出现时间与空闲占用。
- 采样方式：进程树（根进程 + 全部子进程）逐秒采样，按进程名聚合；每场景 2 段 × 5–6 秒；输出 `env.json`、`samples.json`、`summary.json`。阶段 9 用同一脚本、同一场景复测。
- 环境：Windows 11 家庭版（10.0.26100），AMD Ryzen 9 8940HX（32 逻辑处理器），15.2 GB 内存，GPU：AMD Radeon 610M / NVIDIA RTX 5070 Laptop / 虚拟显示适配器等；PowerShell 5.1.26100.9168；应用版本 3.3.2。
- 产物体积（字节，sha256 见 `docs/bench/stage20/*/summary.json`）：
  - `dist/dx-app-3.3.2.exe`：5,780,992
  - `dist/DroidExtend-Setup-3.3.2.exe`：28,364,474
  - `dist/DroidExtend.apk`：162,083
  - `tools/native/DroidCapture.exe`：221,696
- 实测（原始样本 `docs/bench/stage20/{idle,streaming}/{samples.json,summary.json}`）：

| 场景 | 启动 | 进程树工作集（中位） | 进程树私有提交（中位） | CPU 占用（占总 CPU，均值） | 线程 | 句柄 |
| --- | --- | --- | --- | --- | --- | --- |
| idle（新启动、非管理员、空数据目录 + 种子设置） | 窗口出现 147 ms | 363.10 MB（WebView2 337.22 + dx-app 25.88） | 199.43 MB | 0.164%（WebView2 0.42、app 0.06） | 256 | 3545 |
| streaming（附着到已运行的 3.3.2 实例，2560×1700@120 extend、hevc_nvenc、约 120 fps） | — | 164.31 MB（DroidExtend 19.52 + DroidCapture 22.05 + conhost 7.31 + WebView2 115.44） | 421.08 MB | 0.303%（DroidCapture 0.67、DroidExtend 0.31、WebView2 0.09） | 329 | 4568 |

- 说明与缺口（不编造数据）：
  - idle 是新进程（WebView2 使用全新用户数据目录，占用偏高）；streaming 附着长期运行的实例（WebView2 使用已有配置），两者 WebView2 内存不可直接横比；阶段 9 需在相同条件下复测。
  - `connected`（已连接未投屏）、`highfps`（高分辨率高帧率）、`connectloop`（多次连断）本阶段未采集：前两者需操作真实界面/投屏状态，后者需自动连断驱动；脚本已支持用 `-TargetPid` 在相应状态下采集，阶段 9 补齐并对比。
  - streaming 场景中 DroidCapture 的 CPU 份额最高，进一步说明采集/编码在子进程而非 UI 进程。

## 10. 风险清单

1. `gui.rs` 5592 行把 Bridge 状态、设置表单、UI 文案与业务编排混在一起：阶段 4 抽取 Service 时需按第 4 节清单逐函数迁移，避免行为漂移；先加回归测试再切 IPC。
2. 业务子进程（DroidCapture.exe、FFmpeg、adb、VDD/PNP）的生命周期与退出清理目前由 `gui.rs` 的 `shutdown`/`stop_blocking`/`cleanup_orphans_inner` 调度；迁到 Engine 后必须保留孤儿清理与掉线恢复，且 UI 崩溃不能遗留孤儿。
3. 更新/安装器与两个进程的协同（关闭、文件占用、失败回滚）是阶段 8 的高风险点；Inno Setup 需配置同时关闭两个进程。
4. 权限模型（D2 B）下 UI/Engine 同为管理员，安全性收益有限；管道 ACL + 对端校验不能省。
5. 现有 65 个阶段测试 + 29 个 dx-shell 无窗口测试 + 前端契约高度依赖现有 Bridge 结构；阶段 5 必须保持 act/set 白名单与快照键不变。
6. 测试里的中文断言依赖 `DX_SYSTEM_LANG`/locale，新增协议/IPC 测试需在英文 locale 下也通过。
7. WebView2 内存是 idle 工作集的大头（约 93%），性能验收时要单列 WebView2 与 UI/Engine 自身占用。
8. 无异步运行时，IPC 读/写/等待需要 std 线程 + 条件变量/通道实现；避免阻塞 UI 事件循环，避免无界队列。

## 11. 最小改造路线（摘要，阶段 1 展开）

1. 阶段 2–3：新建 `rust/dx-engine-protocol`、`rust/dx-ipc`，不动 `dx-protocol`。
2. 阶段 4：新建 `rust/dx-engine`（`DroidExtend.Engine.exe`）与服务层；第一步在进程内把 `gui.rs` 编排函数抽成 Service（行为不变、测试全绿、单独提交），第二步加 IPC server + 命令行入口。
3. 阶段 5：Bridge 改为 IPC client 适配；保持 30 act/33 set 字段与快照结构；加 Engine 连接状态 UI 与自动重连。
4. 阶段 6：确认不引入预览/共享内存通道（D7）。
5. 阶段 7–8：生命周期、单实例、崩溃恢复；独立构建（UI / Engine / 完整）、版本与更新、安装器关闭双进程。
6. 阶段 9–10：用 `tools/bench/bench.ps1` 复测并出对比报告，最终验收。

## 12. ADR D1–D10（待评审冻结）

| 编号 | 决定 | 理由 | 主要影响文件 | 回退 |
| --- | --- | --- | --- | --- |
| D1 | 新建 `dx-engine-protocol`（消息/DTO/错误/版本/能力）与 `dx-ipc`（Named Pipes 传输）；`dx-protocol` 不动 | 设备线协议与 UI↔Engine 协议生命周期/依赖方向不同 | `rust/Cargo.toml`、新 crate、`dx-protocol`（只读） | 删除两个新 crate；业务代码未动 |
| D2 | 方案 B：UI 保持管理员，Engine 随 UI 提权；通知 helper 保留；管道 ACL 仅当前用户 + PID/SID 校验 | 改动小、单次 UAC；安全收益有限但可接受 | `win.rs`、`cli.rs`、新 `dx-engine`、`dx-shell/single.rs`、`DroidExtend.iss` | 回退为 UI 拉起非提权 Engine（需重验计划任务/更新） |
| D3 | `DroidExtend.exe` 保留全部现有 CLI 子命令与隐藏 `notify` helper；Engine 只提供 `--version`、`--diagnose`（可选只读）与内部启动参数 | 现有脚本、计划任务、通知 helper 依赖该入口 | `dx-app/src/cli.rs`、新 `dx-engine` 入口 | 保持现状即可回退 |
| D4 | Engine 是 `settings.json` 唯一写入者（SettingsService）；UI 启动读快照、修改走 RPC；窗口位置等纯 UI 偏好留 UI；通知/自动更新开关仍属业务设置 | 避免两个进程双写冲突 | `dx-core::settings`、`gui.rs`、`dx-shell` 配置项 | 暂时允许 UI 直写（不推荐） |
| D5 | Engine 每用户会话单实例；UI 启动/重连/关闭协调；UI 正常退出且无活动投屏立即退出，有投屏默认继续、宽限期（如 30 秒）无重连则安全停止；不用 Job Object 强杀 | 满足崩溃隔离与资源回收 | 新 `dx-engine` 生命周期、`dx-shell/single.rs`、`gui.rs` 退出流程 | 调整宽限期或改为立即停止（配置项） |
| D6 | `dx-update` 归 Engine（UpdateService）：下载校验 → 通知 UI → 停止 session → 分离启动安装器 → 双进程退出 → 安装器覆盖；Inno Setup 关闭两个进程；失败保留旧 exe 备份；自启动任务参数不变 | 文件占用与回滚要求 | `dx-update/src/install.rs`、`tools/installer/DroidExtend.iss`、`xtask/src/release.rs`/`build.rs` | 保留旧安装器行为（只关 UI 进程） |
| D7 | 阶段 6 默认结论：不引入共享内存/D3D 共享/独立预览通道；视频路径不经过 UI；只保留控制、状态、统计走 IPC | UI 无实时预览需求，避免无收益复杂度 | 文档与阶段 6 报告；代码不动 | 未来另立项目做性能测试 |
| D8 | 阶段 0 采集基准并入库 `tools/bench/bench.ps1`，阶段 9 用同一脚本复测 | 可复现、可对比 | `tools/bench/bench.ps1`、`docs/bench/stage20/` | 数据保留，脚本可重跑 |
| D9 | 应用版本统一：`set-version` 同步两个 exe 字面量；协议版本独立（`PROTOCOL_VERSION` 1.0）；握手交换版本与能力；同 MAJOR 兼容；不兼容给出明确错误与升级指引 | 避免应用版本与协议版本耦合 | `rust/Cargo.toml`、`xtask/src/*`、新协议 crate、`verify-version` 契约测试 | 保持双 exe 同版本发布即可 |
| D10 | 先在进程内把 `gui.rs` 编排逻辑抽到 Engine 侧 Service（行为不变、测试绿、单独提交），再切 IPC 与 crate 依赖；`dx-shell` 去掉 dx-session/dx-update（实测 dx-core 也未引用） | 降低一次性切换风险，保留可回退提交 | `gui.rs`、新 `dx-engine`、`dx-shell/Cargo.toml` | 每个阶段一个提交，可单独回退 |

## 13. 阶段 0 验收对照

- 审计与 ADR：本文件 + 英文版；含现状核对、依赖图、调用清单、职责/进程归属、外部进程与资源所有权、权限差异、风险、最小改造路线、ADR。
- 基准脚本与原始数据：`tools/bench/bench.ps1`（语法检查通过）；`docs/bench/stage20/{idle,streaming}/{env,samples,summary}.json`、`docs/bench/stage20/seed-settings.json`。
- 未修改业务代码：`git status` 仅新增 `docs/STAGE20_DUAL_PROCESS_AUDIT*.md`、`docs/bench/stage20/`、`tools/bench/bench.ps1`；`cargo test --offline --workspace` 全绿（39 suites / 1508 passed / 4 ignored）。
- 待评审：D1–D10 冻结后进入阶段 1（目标架构与边界定义）。
