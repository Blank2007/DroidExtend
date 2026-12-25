# 阶段 10：最终验收与交付报告

> 依据：《DroidExtend 双进程拆分与接口设计阶段任务（修订版 v2）》§12（阶段 10 最终验收）、§13（每阶段交付与验收模板）、§15（最终交付报告 20 项）；英文版 [STAGE210_FINAL_ACCEPTANCE.en.md](STAGE210_FINAL_ACCEPTANCE.en.md)。
> 过程报告：[阶段 0 审计](STAGE20_DUAL_PROCESS_AUDIT.md)、[阶段 1 架构](STAGE21_ARCHITECTURE.md)、[阶段 3 IPC](STAGE23_IPC.md)、[阶段 4 Engine](STAGE24_ENGINE.md)、[阶段 5 UI Bridge](STAGE25_UI_BRIDGE.md)、[阶段 6 视频通道](STAGE26_VIDEO_CHANNEL.md)、[阶段 7 生命周期](STAGE27_LIFECYCLE.md)、[阶段 8 构建更新](STAGE28_BUILD_UPDATE.md)、[阶段 9 性能复测](STAGE29_PERFORMANCE.md)；协议文档 [ENGINE_PROTOCOL.md](ENGINE_PROTOCOL.md)。
> 验收提交：`main` 上的阶段 10 文档提交（代码基线为阶段 9 的 `098e488`；本阶段只提交文档与 `dx-engine/src/tests.rs` 的注释缩进，并重新构建不入库的 `dist/`）。应用版本保持 **3.3.2**，未发版（用户指示：做完不发布）。真机实测补记（2026-12-25 晚，手机已连接，同一 `dist/` 构建 `8a321c4`）见 §8.6，数据存档 `docs/bench/stage10/`。

## 0. 结论摘要

- **验收结论：通过（附 2 项已知缺口）。** 任务 v2 §12 的架构、功能、稳定性、工程四类条目逐条核对通过；唯一未在本会话执行的是需要管理员 UAC 的可视安装/升级/回滚桌面演练（脚本路径由 `dx-update` e2e 与 `xtask` 打包测试覆盖，见 §10），不属于代码缺陷。协议层有两个专用诊断请求（`diagnostic_linkspeed`、`diagnostic_cursor_check`）在 Engine 侧仍返回 `not_migrated`（`rust/dx-engine/src/engine.rs:554-555`），但对应的 UI 功能（桥接动作 `linkspeed`/`cursorCheck`）在 `app.rs` 内实现并可用，见 §4.3 与 §10。
- **架构**：UI（`DroidExtend.exe`）与 Engine（`DroidExtend.Engine.exe`）是独立进程；`cargo tree` 证明 `dx-shell`/`dx-app` 的依赖树里没有 `dx-session`/`dx-update`/`dx-device`/`dx-display`/`dx-media`/`dx-input`/`dx-protocol`/`dx-engine`，`dx-engine` 的依赖树里没有 `dx-shell`/`tao`/`wry`/`webview2`；`dx-engine-protocol` 是双方唯一公共业务协议（39 请求 / 17 响应载荷 / 11 事件 / 11 错误码，协议 1.0），`dx-protocol` 未承载 UI↔Engine 消息，`dx-ipc` 只依赖协议 crate。
- **功能**：设备管理、虚拟显示器、采集/编码/传输、输入、Session、日志、设置、更新修复、公告、托盘/通知、自启动、单实例、安装包部署两个 exe 全部保留；阶段 9 生命周期演练实测：杀 Engine → UI 1.89 s 拉起新 Engine、4.55 s 恢复投屏；杀 UI → Engine 存活、新 UI 0.64 s 接管；残帧断连 0.33 s 恢复；`connectloop` 5/5 通过；空闲退出 0.80 s。
- **真机实测（2026-12-25 晚，手机 `24091RPADC · d1de99c4`，镜像模式，非管理员）**：经真实 Engine 管道 `ui_act` 驱动，自动投屏 3,133 ms 出流（`h264_nvenc · VBR · 镜像 2560x1600@60`）→ 停止 272 ms → `linkspeed` 174.8 Mbps（USB 2.0 高速，建议上限 131 Mbps）→ `diagnose` 2,306 ms → `cursorCheck` 255 ms 生成报告 zip → 再次 `start` 4,307 ms 恢复投屏 → 窗口关闭（`close_action=quit`）786 ms 后 UI 与 Engine 均退出；`session_running` 全程正确；数据 `docs/bench/stage10/`（§8.6）。
- **稳定性**：Engine 单实例互斥 + 每会话 `InstanceGuard`；UI 断开无会话 400 ms 退出、有会话 30 s 宽限，且只在最后一个 UI 连接断开时开始计时（阶段 9 修复）；断线请求失败/重连；IPC 事件队列有界（256/2048）、pending 64、连接 2，无无限增长；无资源泄漏（5 轮连断停止态工作集 −1.18 MB、线程 +6、句柄 −214）。
- **工程**：`cargo fmt --all -- --check`、`cargo clippy --offline --workspace --all-targets -- -D warnings`、`cargo test --offline --workspace`（**53 suites；1675 passed；0 failed；6 ignored**）、`cargo xtask verify-version`（PASS，3.3.2，versionCode 86，**38 处**字面量）、`cargo xtask check`（PASS）、`cargo xtask build all`（exit 0，APK/UI/Engine/安装包）全部通过；无新增第三方依赖（`Cargo.lock` 仅新增 `dx-engine`、`dx-engine-protocol`、`dx-ipc` 三个 workspace 包）；无异步运行时、无 `windows` crate 全家桶；无视频帧过 IPC。
- **体积与资源**：单进程 5,780,992 B → 双进程 3,077,632 + 6,123,520 = **9,201,152 B**（+59.2%）；安装包 28,364,474 → **28,885,449 B**（+1.84%）；APK 162,083 B 不变。同条件 `idle`：工作集 363.10 → **364.19 MB**（+0.3%），CPU 0.164% → **0.126%**，启动 147 → 1413 ms（UI 先启动 Engine 并 `hello` 握手再建窗口，阶段 5 起的既有设计）。同条件 `streaming`：CPU 0.303% → **0.301%**，线程 329 → 333.5，句柄 4568 → 4475。
- **权限模型**：采用 D2 方案 B（UI 保持管理员，Engine 随 UI 继承令牌；方案 A 未采用，无方案 A 验证项）；管道 DACL 仅当前用户 SID + `PIPE_REJECT_REMOTE_CLIENTS` + 双向 PID/TokenSID 校验，见 §13。
- **未完成**：真实 UAC 可视化安装/升级/回滚演练（需要可交互的提权桌面）；协议层 `diagnostic_linkspeed`/`diagnostic_cursor_check` 仍为 `not_migrated`（UI 功能走 `ui_act` 可用，见 §4.3、§10）；UI 重设计 / WinUI 3 评估按任务书留在独立项目（§14）。

## 1. 目标与范围

- 目标：按任务 v2 §12 对阶段 0–9 的拆分结果做最终验收，并按 §15 交付完整的最终交付报告（20 项）、按 §13 记录构建/测试命令与原始结果、未完成事项、回退提交与下一步。
- 范围：仓库 `main` 上的代码、脚本、文档与基准数据；不改业务功能、不升版本、不发版。本阶段只做了：注释缩进格式化（`cargo fmt` 对阶段 9 新增测试的注释）、按最终源码重建 `dist/`、新增本报告与英文版、同步 README（中英）与开发日志 / CHANGELOG.en。
- 不在范围：UI 重设计、WinUI 3 评估（任务 v2 明确为独立项目）；真实发版（用户指示不发布）。

## 2. 拆分前架构和问题分析（第 1 项）

阶段 0 审计对象为 `main @ 35c50ca`（v3.3.2，单进程）。要点与原报告 [STAGE20_DUAL_PROCESS_AUDIT.md](STAGE20_DUAL_PROCESS_AUDIT.md) §2–§4 一致：

- **一个进程承担全部职责**：`DroidExtend.exe`（5,780,992 B）同时包含 WebView2 界面（`dx-shell`：tao/wry/托盘/单实例/关闭状态机）与全部业务编排（`rust/dx-app/src/cli/gui.rs` 5,592 行，直接调用 `dx-device` 12 类、`dx-display`、`dx-session`、`dx-media`、`dx-input`、`dx-update`（31 处引用）、`dx-protocol`）。`dx-shell` 的 `Cargo.toml` 甚至声明了零引用的 `dx-session`/`dx-update`。
- **崩溃影响面大**：WebView/UI 崩溃即整个投屏会话、采集线程、虚拟屏编排一起消失，无法让传输/采集与界面解耦。
- **UI 线程与阻塞流程混在一起**：窗口事件循环里跑异步 `begin_start`、`stop_blocking`、更新下载校验、VDD 安装、adb 操作，阻塞调用只能靠事件泵与线程规避（阶段 5 前的架构债务）。
- **无法独立构建/更新**：安装包只有一个 exe；更新安装器会替换正在运行的程序；没有可单独升级、可回滚的 Engine 产物。
- **边界不可测**：业务调用全部在 `gui.rs` 内直接函数调用，没有可版本化的协议与可替换传输层，缺乏 Engine 侧独立测试入口。
- **权限现状**：`dx-app` 通过 `ShellExecuteW "runas"` 自提权（`dx-app/src/win.rs`，现 `dx-core/src/win.rs` 的 `ensure_elevated`），所有业务以管理员令牌运行；托盘气泡走 Explorer 令牌的 `notify` 隐藏子命令。
- **视频通道事实**（阶段 0 修正 v2 描述）：native 路径由 `DroidCapture.exe` 完成采集/编码（进程树含 `DroidExtend`、`DroidCapture`、`conhost`、`msedgewebview2`）；FFmpeg 是软件编码/备用路径；UI 无实时预览，只收状态与指标。
- **外部依赖**：ADB、FFmpeg、`DroidCapture.exe`、VDD/PNP 工具、PowerShell、安装器；单实例命名对象 `Local\DroidExtend.SingleInstance`；自启动计划任务 `DroidExtend.exe gui --minimized --stream`。

## 3. 拆分后架构（第 2、3、4 项）

### 3.1 架构图（第 2 项）

```text
                 +---------------------------------- DroidExtend.exe (UI, dx-app, 管理员/自提权)
                 |  tao 窗口 + wry WebView2（前端 app.js 原样保留）
                 |  dx-shell: 窗口/托盘/单实例/关闭状态机/Bridge 远程化/EngineLink 监督与重连
                 |  dx-app: CLI 转发（--version 本地）、notify helper、启动入口
                 +----------------------------+---------------------------+
                                              |  Named Pipe
                                              |  \\.\pipe\DroidExtend.Engine.<SID>
                                              |  帧 = u32 LE 长度 + UTF-8 JSON
                                              v
                 +---------------------------------- DroidExtend.Engine.exe (Engine, dx-engine, 随 UI 提权)
                 |  dx-engine: 生命周期(Starting→Ready→Draining→Stopping→Stopped)
                 |    EngineServer(IPC) + EventHub(TaskTable/LogStore/Subscription)
                 |    services: Settings / Device / Display / Projection / Update / Announcements / EngineStatus
                 |    app.rs: 原 GuiBackend 业务实现（原样迁入）
                 +----+-----------+-----------+-----------+-----------+---------+
                      |           |           |           |           |         |
                 dx-device   dx-display  dx-session  dx-media   dx-input   dx-update
                   (adb)       (VDD)     (编排/TCP)  (采集/编码) (触控注入) (更新/公告)
                      |           |           |           |           |
                 adb.exe / adb server   VDD/nefcon   DroidCapture.exe / ffmpeg   adb reverse tcp:27183
                      |           |           |           |
                 Android 手机（APK）  USB 数据线（视频/控制帧走既有 TCP 通道，不经过 IPC）
```

`dx-engine-protocol`（纯类型，无 I/O）与 `dx-ipc`（传输层，不依赖业务 crate）位于两个进程之间的协议/传输边界；`dx-protocol` 仍然只承载 PC↔Android 线协议，未混用。

### 3.2 职责边界（第 3 项）

| 能力 | UI 进程（`dx-app` + `dx-shell`） | Engine 进程（`dx-engine` + 业务 crate） |
| --- | --- | --- |
| 窗口、WebView2、前端页面、托盘、单实例、关闭状态机 | 负责 | 不负责（不依赖 `tao`/`wry`/窗口） |
| Bridge 命令（原 `act`/`snapshot`/`logs` 等） | 窗口事件经 `ui_act`/`ui_event`/`ui_geometry`/`ui_boot` 转发；解码回复、渲染、主题/关闭动作 | 在 Engine 内实现业务请求（`engine.rs` dispatch）与 Bridge 动作（`app.rs::dispatch_act`）；其中 `diagnostic_linkspeed`/`diagnostic_cursor_check` 两个专用协议请求仍返回 `not_migrated`，对应 UI 功能由 `ui_act` 的 `linkspeed`/`cursorCheck` 动作实现（`app.rs:4576-4577`） |
| 设备管理（adb/反连/APK/USB 驱动/诊断） | 仅展示与发起请求 | 负责 |
| 虚拟显示器（VDD 安装/挂载/修复/清理） | 仅展示与发起请求 | 负责 |
| 采集、编码、视频传输（native/FFmpeg） | 不参与 | 负责（会话在 Engine 内，D7） |
| 输入注入（触摸/键盘/鼠标） | 不参与 | 负责 |
| Session 编排与生命周期 | 只转发 start/stop，监视 `engine` 状态 | 负责；UI 退出有会话时 30 s 宽限 |
| 设置读写（`settings.json`） | 经 `settings_*` 请求 | **唯一写入者**（D4） |
| 更新/公告（检查、下载、校验、安装脚本、已读状态） | 只转发并展示 | 负责（D6） |
| 日志与监控 | `ui_logs` / `logs` 事件展示 | `LogStore`（4000 行环）+ 日志事件 |
| 管理员权限 | UI 自提权（`ensure_elevated`） | 由 UI 经 `CreateProcess` 启动，继承同一管理员令牌（D2 方案 B） |
| 通知 | GUI 通知经 Expless 令牌的 `notify` 子命令 / 托盘气球 | Engine 决定通知内容，经 `ui` 事件或 `notify` 动作交 UI 执行 |

### 3.3 Crate 归属和依赖关系（第 4 项）

`cargo tree --offline -p <crate> --edges normal` 实测（2026-12-25，`rust/`）：

| crate | 归属/职责 | 依赖树内本仓库 crate | 禁止项核对 |
| --- | --- | --- | --- |
| `dx-engine-protocol` | 公共协议（唯一 UI↔Engine 业务协议） | 无（仅 `serde`、`serde_json`） | 不依赖任何业务 crate/IPC/窗口 |
| `dx-ipc` | 传输层（命名管道、framing、pending、事件队列、重连） | `dx-engine-protocol` | 不依赖业务 crate |
| `dx-engine` | Engine 入口、服务层、`EngineServer`、`app.rs`（原 GUI 业务） | `dx-core`、`dx-device`、`dx-display`、`dx-input`、`dx-media`、`dx-protocol`、`dx-session`、`dx-update`、`dx-engine-protocol`、`dx-ipc` | 树内**无** `dx-shell`/`tao`/`wry`/`webview2` |
| `dx-shell` | UI 壳：窗口/托盘/单实例/关闭状态机/Bridge 远程化 + 引擎监督 | `dx-core`、`dx-engine-protocol`、`dx-ipc`（另 `serde_json`、`tao`、`wry`） | 树内**无** `dx-session`/`dx-update`/`dx-device`/`dx-display`/`dx-media`/`dx-input`/`dx-protocol`/`dx-engine` |
| `dx-app` | UI 进程入口与 CLI | `dx-app`、`dx-core`、`dx-engine-protocol`、`dx-ipc`、`dx-shell` | 同上；CLI 业务子命令转发给 Engine（`dx-app/tests/launcher.rs::forwards_commands_verbatim_to_the_engine`） |
| `dx-core` / `dx-device` / `dx-display` / `dx-media` / `dx-input` / `dx-session` / `dx-update` / `dx-protocol` | Engine 内部业务/基础 crate | 原依赖关系 | 业务保持模块化，不拆独立进程；`dx-core` 提供纯类型（`VERSION`、`STAGE`、i18n、`NotifyKind`、clock）与 Engine/UI 共用基础（`job`、`session` 钩子、`win`） |
| `xtask` | 构建/版本/发布入口 | `dx-core`、`serde_json` | — |

- 全部依赖树中**没有** `tokio`、`async-std`、`futures`、`smol`（脚本 `trees-*.txt` 逐项扫描），符合“无异步运行时”约束。
- workspace 成员从 11 个增加到 **14 个**（新增 `dx-engine-protocol`、`dx-ipc`、`dx-engine`）。
- 依赖分层：UI → `dx-ipc`(client) → `dx-engine-protocol`；Engine → `dx-ipc`(server) → `dx-engine-protocol`；业务 crate 不感知 IPC 与 UI。

## 4. 协议与传输（第 5、6、7、8 项）

### 4.1 `dx-engine-protocol` 完整接口目录（第 5 项）

文件（`rust/dx-engine-protocol/`）：`src/lib.rs`、`version.rs`、`capabilities.rs`、`envelope.rs`、`error.rs`、`requests.rs`、`responses.rs`、`events.rs`、`dto.rs`、`tests/wire.rs`。crate 无 I/O、无业务依赖（只依赖 `serde`、`serde_json`），`unsafe_code = "deny"`。

- **版本**：`PROTOCOL_MAJOR=1`、`PROTOCOL_MINOR=0`、`SUPPORTED_MIN_MINOR=0`、`SUPPORTED_MAX_MINOR=0`；`SUPPORT_WINDOW = 1.0–1.0`；支持窗口主导，`minor` 允许向后兼容（同 major 内 `classify` 返回兼容/升级建议）。
- **信封** `Envelope`：`protocol_version{major,minor}`、`request_id`（请求/响应非 0；事件为 0）、`kind`（`request`/`response`/`event`）、`task_id`（1–64 B）、`seq`（仅事件，从 1 单调递增）、`timestamp`（Unix ms）、`idempotency_key`（仅写请求，1–128 B）、`payload`（请求 `{method, params}`、响应 `{data|error}` 恰好其一、事件 `{event, ...}`）。`validate()` 校验字段组合，`decode()` 先校验再按 kind 解析，`serde` 对未知字段/未来枚举容错；`Envelope::event(seq, …)` 拒绝 `seq == 0`。
- **能力协商** `Feature` 11 项：`device_management`、`display_management`、`projection`、`input_control`、`settings`、`announcements`、`updates`、`diagnostics`、`logs`、`task_control`、`prompts`（未知名称降级 `unknown`，`Capabilities` 交集/并集过滤 unknown）。
- **请求目录（39；32 个业务请求 + 7 个 UI 兼容桥请求）**：

| # | method | 参数（摘要） | 成功载荷 |
| --- | --- | --- | --- |
| 1 | `hello` | `HelloRequest{client, capabilities, protocol_version}` | `hello` |
| 2 | `snapshot` | — | `snapshot`（带 rev） |
| 3 | `engine_status` | — | `engine_status` |
| 4 | `engine_shutdown` | `{reason, grace_ms}` | `done` |
| 5 | `cancel` | `{target: request id / task id}` | `cancel` |
| 6 | `settings_get` | — | `settings` |
| 7 | `settings_update` | `{changes}` | `settings` |
| 8 | `settings_reset` | — | `settings` |
| 9 | `device_list` | — | `device_list` |
| 10 | `device_refresh` | — | `device_list` |
| 11 | `device_diagnose` | `{serial?}` | `task_accepted` |
| 12 | `device_install_apk` | `{serial?, force}` | `task_accepted` |
| 13 | `device_install_usb_driver` | — | `task_accepted` |
| 14 | `display_attach` | `{width, height, refresh_hz}` | `display` |
| 15 | `display_detach` | `{display_id?}` | `display` |
| 16 | `display_vdd_on` | — | `display` |
| 17 | `display_vdd_off` | — | `display` |
| 18 | `display_install` | — | `task_accepted` |
| 19 | `display_uninstall` | — | `task_accepted` |
| 20 | `display_cleanup_orphans` | — | `done` |
| 21 | `display_fix` | — | `task_accepted` |
| 22 | `session_start` | `{serial?, restart}` | `session` |
| 23 | `session_stop` | — | `session` |
| 24 | `session_state` | — | `session` |
| 25 | `update_check` | — | `update` |
| 26 | `update_install` | `{version?}` | `task_accepted` |
| 27 | `announcements_check` | — | `announcements` |
| 28 | `announcements_read` | `{ids}` | `announcements` |
| 29 | `task_answer` | `{task_id, prompt_id, choice}` | `done` |
| 30 | `diagnostic_linkspeed` | `{serial?}` | `diagnostic` |
| 31 | `diagnostic_cursor_check` | — | `diagnostic` |
| 32 | `logs_get` | `{limit?, before_ms?}` | `logs` |
| 33 | `ui_snapshot` | — | `ui`（原 `snapshot` 载荷原样返回） |
| 34 | `ui_logs` | `{since}` | `ui` |
| 35 | `ui_act` | `{name, payload}` | `ui`（`UiReply{value}` = 原前端 Bridge 回复结构） |
| 36 | `ui_event` | `{event, payload}` | `done` |
| 37 | `ui_geometry` | `{geometry}` | `done` |
| 38 | `ui_boot` | — | `ui_boot` |
| 39 | `ui_shutdown` | `{reason: quit / power_off}` | `done` |

- **响应目录（17 种成功载荷 + 错误）**：`hello`、`snapshot`、`engine_status`、`done`、`task_accepted`、`cancel`、`settings`、`device_list`、`display`、`session`、`update`、`announcements`、`task`、`logs`、`diagnostic`、`ui`、`ui_boot`；成功与错误通过 `data`/`error` 互斥校验。
- **核心 DTO**：`EngineInfo{version,pid,started_at_ms}`、`EngineLifecycle{starting,ready,draining,stopping,stopped,unknown}`、`EngineStatus{lifecycle,info,snapshot_rev,capabilities,active_tasks,session_running}`、`ClientInfo{name,version,pid}`、`HelloAck{engine,protocol,capabilities,snapshot_rev}`、`DeviceState{connected,offline,unauthorized,connecting,unknown}`、`SessionState`、`DisplayState`、`UpdateState`、`AnnouncementsState`、`AskState`、`LogsPage`、`TaskState` 等（完整定义见 [ENGINE_PROTOCOL.md](ENGINE_PROTOCOL.md) §8）。

### 4.2 `dx-ipc` 实现说明（第 6 项）

- **管道**：`\\.\pipe\DroidExtend.Engine.<当前用户 SID>`（测试/并行实例可加后缀，由 `DX_INSTANCE_SUFFIX` 决定）；`FILE_FLAG_FIRST_PIPE_INSTANCE` 防止两个 Engine 抢占同一个名字。
- **安全**：SD 只给当前用户 SID 完全访问（`create_security_descriptor`），`PIPE_REJECT_REMOTE_CLIENTS`；连接后**双方**都用 `GetNamedPipeClientProcessId/ServerProcessId` + `OpenProcessToken` + `GetTokenInformation(TokenUser)` 校验对端 PID 的 Token SID 与当前用户一致（`query_peer`/`server_peer`/`client_peer`），不匹配则拒绝。
- **帧格式**：4 字节小端长度 + UTF-8 JSON `Envelope`；默认帧上限 **8 MiB**；超长帧断开连接；半帧被缓冲直到补齐或断连。
- **限值与队列**（`limits.rs`）：`max_pending_requests=64`、`max_event_queue=256`（硬顶 2048）、`max_connections=2`（1 UI + 1 诊断）、`max_inbound_requests=64`、`request_timeout=30 s`、`connect_timeout=3 s`；写端背压等待、读端分流。
- **多路复用**：`PendingTable` 以 `request_id` 配对响应；超时/取消后移除等待者（迟到响应计入未匹配并丢弃）；`Connection` 支持取消令牌与 `close()`。
- **事件投递**：`EventQueue` 每订阅者独立、有界；`must_deliver` 背压（不丢弃）、`coalesce(key)` 合并（`metrics`、`task_progress`、`logs`）、`droppable` 允许丢弃；丢弃数附在下一批 `logs` 的 `dropped` 字段；`seq` 每连接严格递增；掉线后靠带 `rev` 的 `snapshot` 恢复，不靠事件补发。
- **客户端**：`IpcClient`（多路复用、后台读线程、请求超时、取消、`reconnect` 重试与退避）；`IpcServer`/`Connection`/`InboundRequest` 供 Engine 使用；连接级错误（对端崩溃、管道关闭）令所有 pending 请求以 `disconnected` 失败。
- **测试**（`rust/dx-ipc/tests/pipe.rs`，真实命名管道）：`snapshot_round_trip_and_peer_identity`（含对端 PID/SID 身份断言）、`fragmented_frames_are_reassembled_and_answered`、`concurrent_requests_are_matched_to_their_waiters`、`timed_out_request_is_removed_and_late_response_is_unmatched`、`oversized_frame_disconnects_the_connection`、`events_are_coalesced_and_must_deliver_events_are_kept_in_order`、`must_deliver_events_apply_backpressure_instead_of_dropping`、`max_connections_are_enforced_and_freed_when_a_connection_closes`、`missing_server_times_out_and_busy_pipe_name_is_rejected`、`dropping_the_server_fails_pending_requests_and_client_reconnects`、`duplicate_responses_are_ignored_and_do_not_break_the_connection`、`cancel_request_returns_a_cancel_ack_and_idempotency_key_reaches_the_server`、`too_many_pending_requests_are_rejected_locally`。
- **性能微基准**（`tests/metrics_bench.rs`、`dx-engine/tests/ipc_traffic_bench.rs`）：见 §9.3。

### 4.3 请求、响应、事件与错误码清单（第 7 项）

- **请求（39）与响应（17 种成功载荷）**：见 §4.1 的请求表与响应清单；完整参数结构在 [ENGINE_PROTOCOL.md](ENGINE_PROTOCOL.md) §5–§6 与 `requests.rs`/`responses.rs`。写操作可带 `idempotency_key`，重试同一键不重复执行（`cancel_request_returns_a_cancel_ack_and_idempotency_key_reaches_the_server`）。
- **事件（11）**：

| `event` | 载荷 | 投递策略 | 说明 |
| --- | --- | --- | --- |
| `engine_state` | `{lifecycle, snapshot_rev, active_tasks}` | must_deliver | 生命周期变化 |
| `task_update` | `{task}` | 终态 must_deliver，非终态 coalesce(task_progress) | 任务推进/终态 |
| `device_changed` | `DeviceList` | must_deliver | 设备列表变化 |
| `display_changed` | `DisplayState` | must_deliver | 虚拟显示状态变化 |
| `session_changed` | `SessionState` | must_deliver | 会话状态（不含指标） |
| `metrics` | `{session, snapshot_rev, timestamp_ms}` | coalesce(metrics) | 约 10 Hz 实时指标 |
| `update_changed` | `UpdateState` | must_deliver | 更新流程状态 |
| `announcements_changed` | `AnnouncementsState` | must_deliver | 公告状态 |
| `logs` | `LogBatch{entries, dropped}` | coalesce(logs) | 日志行，有界合并并报告丢弃数 |
| `ask_changed` | `AskState` | must_deliver | 待回答提问变化 |
| `ui` | `UiEvent{kind, data}`（`theme_changed`/`quit`/`hidden_to_tray`/`shown`/`max_changed`） | must_deliver | UI 通知 |

- **错误码（`ErrorCode`，11）**：`invalid_argument`、`not_found`、`busy`、`permission`、`resource`、`ipc`、`internal`、`version_incompatible`、`cancelled`、`timeout`、`unknown`；错误载荷 `{code, message, retryable, resource?, details?}`；`version_incompatible` 带 `UpgradeGuidance`：`upgrade_application`、`upgrade_peer`、`incompatible_builds`。
- **未迁移动作的约定与现状**：阶段 4 中仍由 UI 承担的动作在 Engine 返回结构化 `resource` 错误（`not_migrated(op)`）；阶段 5 起这些动作经 `ui_act` 桥接迁入 Engine（`app.rs` 的 `dispatch_act` 覆盖全部 Bridge 动作）。截至阶段 10，协议层的专用请求 `diagnostic_linkspeed` 与 `diagnostic_cursor_check` 在 `rust/dx-engine/src/engine.rs:554-555` 仍返回 `Err(not_migrated(...))`，尚无 Engine 侧实现；UI 实际使用的诊断入口是 `ui_act`（`name="linkspeed"`/`"cursorCheck"` → `app.rs:4576-4577` 的 `ActName::Linkspeed`/`CursorCheck`），功能正常。该缺口列入 §10 未完成事项，未在本阶段补实现（避免无评审改动行为）。

### 4.4 协议版本兼容策略（第 8 项）

- **应用版本与协议版本解耦（D9）**：应用版本来自 `rust/Cargo.toml`（3.3.2），协议版本来自 `dx-engine-protocol/src/version.rs`（1.0，支持窗口 1.0–1.0）；`cargo xtask verify-version` 检查 38 处字面量并新增 `check_protocol_versions` 校验协议常量与文档一致。
- **握手**：UI 连接后第一条请求必须是 `hello`（否则 `invalid_argument`/`busy` 拒绝，重复 `hello` 被拒）；Engine 用 `check_peer_version` 分类：
  - major 不同 → `version_incompatible`（`incompatible_builds`，提示成对更新），响应后断开；
  - 同 major、minor 超出支持窗口 → `version_incompatible`（`upgrade_application` 或 `upgrade_peer`）；
  - 兼容（同 major、minor 在窗口内）→ 返回 `HelloAck{engine, protocol, capabilities(交集), snapshot_rev}`。
- **容错**：未知信封字段忽略、未知枚举降级（`Feature::Unknown`/`DeviceState::Unknown` 等），新版本增字段不破坏旧客户端；`decode` 拒绝非法组合（`request_id`/`seq`/`idempotency_key` 约束）。
- **断线恢复**：事件不重放；重连后 UI 重新 `hello` + `snapshot(rev)` 重建状态；快照带 `rev`，事件也带 `snapshot_rev` 供一致性判断。
- **测试**：`dx-engine-protocol/tests/wire.rs`（线格式往返、未知字段/枚举、版本矩阵、错误码、信封校验）；`dx-engine` lib 的 `hello_negotiates…`、`hello_with_incompatible_major_is_rejected`；`tests/pipe.rs` 的 `first_request_must_be_hello`、`duplicate_hello_is_rejected`、`incompatible_protocol_major_is_rejected_and_disconnects`；`dx-app/tests/launcher.rs` 的 `version_works_without_the_engine_and_names_protocol_and_commit`。

## 5. Engine 生命周期与视频通道（第 9、10 项）

### 5.1 Engine 生命周期管理方案（第 9 项）

- **Engine 侧状态机**：`Starting → Ready → Draining → Stopping → Stopped`（`EngineLifecycle` 枚举另含 `unknown` 供兼容）；`engine_state` 事件带 `{lifecycle, snapshot_rev, active_tasks}`；`Ready` 后日志写入 `engine ready (version …, pid …)`。
- **启动顺序**（`dx-engine/src/main.rs`）：加载配置与日志（带进程名/PID）→ 单实例 mutex（`InstanceGuard`）→ 初始化服务（`Engine::new`）→ 启动 IPC server → `mark_ready()`；失败写入 `startup-error` 旁路文件并记日志退出，不静默。
- **单实例**：每个用户会话一个 Engine；第二个 Engine 启动时发现管道已有服务者，`engine_alive_on_pipe` 探测存在后静默 `exit 0`（`second_engine_binary_exits_quietly_when_another_serves_the_pipe`），不产生重复实例。
- **UI 退出路径**：UI 正常退出时发送 `ui_shutdown{reason}`（`ui_shutdown` 置 `ui_quit_started`，后台线程 `backend.shutdown(reason)` 后走 `begin_shutdown`），Engine 在 grace（默认 3 s，最大 30 s）内排空任务，超时取消，记录 `exit_reason`。UI 连接**异常**断开时按 `tick()` 计时：无活动会话 400 ms（`UI_OFFLINE_SETTLE`）后退出，有活跃会话 30 s（`UI_OFFLINE_GRACE`）宽限后退出；计时只在**最后一个** UI 连接断开时开始（阶段 9 修复：`ui_disconnected` 仅在 `previous <= 1` 时清零计数，短命辅助连接不再误触发退出）。
- **崩溃检测与恢复**：UI 侧 `EngineState`：`starting/connected/disconnected/reconnecting/incompatible`；`EngineLink` 用 `try_wait` 检测 Engine 退出（区分崩溃与主动退出），记录 `crashes`/`restarts`/`last_exit`；指数退避重连（250 ms → 2 s，`MAX_FAILED_CONNECTS=6`），必要时重新拉起 Engine；UI 被杀后 Engine 继续存活，新 UI 通过 `hello` 接管同一 Engine（`link_takes_over_an_engine_that_is_already_running`）。
- **会话归属**：会话运行在 Engine 内（D7），UI 崩溃不连带会话；Engine 崩溃后需 UI（或用户）重新 `session_start` 恢复投屏（`lifecycle` 演练：`ui_restart` 之后 Engine 仍 `session_running=true`；Engine 崩溃后 `resume` 经 `ui_act start` 恢复，4.55 s）。
- **系统退出挂钩**：Session 结束消息（`session_end`）通知 Engine 关闭；关机/注销由 Engine 处理 `engine_shutdown{power_off}`。
- **Job 与崩溃清理**：Job Object 仅做资源统计/终止兜底，**不设** `KILL_ON_JOB_CLOSE`（不靠强杀清理，约束 22）；Engine 自行检测父/UI 消失并退出。
- **测试**（阶段 7 新增 14 项，含）：`link_restarts_the_engine_after_it_dies`、`link_takes_over_an_engine_that_is_already_running`、`last_ui_disconnect_shuts_down_idle_engine_without_session`、`partial_frame_and_abrupt_close_leave_the_engine_serving`、`call_after_client_close_fails_with_disconnected_error`、`session_end_message_requests_engine_shutdown`、`shutdown_grace_cancels_stuck_tasks_and_records_exit_reason`、`ui_disconnect_keeps_remaining_connections_counted`（阶段 9 新增）。阶段 9 `lifecycle` 实测数字：Engine 崩溃 → 1.89 s 新 Engine、4.55 s 恢复投屏；UI 重启 → 0.64 s 接管；残帧断连 → 0.33 s 恢复；短命辅助连接 → 38 s 存活；空闲退出 → 0.80 s。

### 5.2 视频及高频数据通道方案与结论（第 10 项，D7）

- **结论**：实时视频帧**不经过** IPC；继续走既有 TCP 数据通道（`dx-protocol` 视频/控制帧到手机），IPC 只承载控制面、状态、日志与约 10 Hz 指标。
- **量化依据**（阶段 6 基准，`docs/bench/stage26/`）：
  - 单向事件 `Event::Metrics`（285 B）p50 **232.3 µs**、p99 **498.8 µs**；
  - `UiSnapshot`（3,050 B 载荷 → 3,091 B 信封）10 Hz 往返 p50 **417.9 µs**、p99 **773.9 µs**；
  - 真实 Engine 的 `ui_snapshot`（3,138 B）p50 **1,397.5 µs**、p99 **2,182.7 µs**；`engine_status`（350 B）p50 401.7 µs；
  - 10 Hz 混合流量约 34 KB/s（0.27 Mbit/s）；0 dropped / 0 coalesced / 0 timeout；`max_event_queue=256`。
  - 反证：8 Mbit/s、60 fps 视频若走 IPC 约 1.06 MB/s（8.5 Mbit/s，约为控制面 31 倍）且 60 条/秒往返 JSON 序列化，延迟/GC 风险不可接受 —— 故不引入共享内存/预览通道，也不把帧数据塞进协议（约束 10）。
- **无帧过 IPC 的证明**：依赖图（`dx-session`/`dx-media`/`dx-input`/`dx-protocol` 不依赖 `dx-ipc`/`dx-engine-protocol`/`dx-engine`）；采集路径 `spawn_pump → server.put(TCP)` 不调用 IPC；协议 crate 中无二进制帧/大块数组类型（只有控制 DTO）；`dx-ipc` 8 MiB 帧上限仅用于控制消息。

## 6. 独立构建和更新方案（第 11 项）

- **统一构建入口** `xtask`（`cargo xtask build apk|ui|engine|installer|all`，`exe` 为 `ui` 别名）：
  - `build apk` → `dist/DroidExtend.apk`（JVM 测试 + aapt2/javac/D8/zipalign/apksigner）；
  - `build ui` → `dist/dx-app-<version>.exe`（release 构建 `dx-app`，安装为 `DroidExtend.exe`）；
  - `build engine` → `dist/dx-engine-<version>.exe`（release 构建 `dx-engine`，安装为 `DroidExtend.Engine.exe`）；
  - `build installer` → `dist/DroidExtend-Setup-<version>.exe`（Inno Setup 6.7.3，`DX_ISCC` 可覆盖）；
  - 两个 exe 可独立编译（`cargo build -p dx-app` / `-p dx-engine`），`dx-engine` 不依赖 UI；`cargo xtask build all` 一次性构建。
- **版本**：`Cargo.toml` 单一来源；`verify-version` 38 处 + `check_protocol_versions`；`dx-core/build.rs` 按 `DX_BUILD_COMMIT` → `git rev-parse --short=12 HEAD` → `unknown` 注入 `BUILD_COMMIT`；`--version` 输出 `DroidExtend 3.3.2 (protocol 1.0, commit …, stage …, stage_name …)`，`--version --json` 提供机器可读字段；`DroidExtend.exe --version` 本地回答，不依赖 Engine 可执行文件；其余参数原样转发给 Engine（`forwards_commands_verbatim_to_the_engine`）。
- **安装包部署**（`tools/installer/DroidExtend.iss`）：安装 `DroidExtend.exe`（UI）与 `DroidExtend.Engine.exe`（Engine）两个 exe 到同一安装目录；安装前（`PrepareToInstall`）与卸载（`[UninstallRun]`）都 `taskkill /F /IM DroidExtend.exe /T` 与 `DroidExtend.Engine.exe /T`，避免文件被占用。
- **应用内更新（D6）**：更新检查/下载/校验/安装脚本准备全部在 Engine（`dx-update` 仅 Engine 依赖）；`apply_update.ps1`：等旧 UI 退出 → 备份 `DroidExtend.exe` 与 `DroidExtend.Engine.exe` 到 `<日志目录>/rollback` → 静默运行安装器（`/SILENT /NORESTART /DIR=<安装目录>`）→ 退出码 0 清理备份并启动新版本；任何非 0 退出码恢复两个 exe、不启动新版本、保留安装器供诊断（`dx-update` e2e `failed_installer_rolls_back_and_does_not_restart`）；UI 只转发 `update_*` 并展示。
- **握手兼容**：启动时 UI 与 Engine 以 `hello` 协商版本，不兼容时 Engine 返回 `version_incompatible` 并断开，UI 显示更新指引（`EngineState::Incompatible`）。

## 7. 改动文件清单与新增依赖（第 12、13 项）

### 7.1 变更总览（`git diff --name-status v3.3.2..HEAD`，含阶段 0–9 与公告/许可证提交）

- 316 files changed，71,630 insertions(+)，6,204 deletions(−)；**新增 256**（其中 `docs/bench/` 181 个基准数据文件）、**修改 36**、**删除 0**。
- 阶段提交（新→旧）：`098e488` 阶段 9、`cf6d2cc` 许可证 MITNC-1.1、`7636a99` 公告、`19c974c` 阶段 8、`6acad74` 阶段 7、`430806d` 阶段 6、`324cddf` 阶段 5、`da92e2f` 阶段 4、`423e94b` 阶段 3、`e20ba00` 阶段 2、`bcd7c15` 阶段 1、`ddffe22` 阶段 0。完整列表可用 `git diff --name-status v3.3.2..HEAD` 复现。

### 7.2 新增（非基准数据，57 个文件；另 `docs/bench/` 181 个、`docs/STAGE2*.md` 18 个阶段报告）

| 区域 | 新增文件 |
| --- | --- |
| `rust/dx-engine-protocol/` | `Cargo.toml`、`src/{lib,version,capabilities,envelope,error,requests,responses,events,dto}.rs`、`tests/wire.rs`（11） |
| `rust/dx-ipc/` | `Cargo.toml`、`src/{lib,client,connection,error,events,framing,limits,pending,server,transport}.rs`、`tests/{pipe,metrics_bench}.rs`（13） |
| `rust/dx-engine/` | `Cargo.toml`、`src/{lib,main,app,engine,events,instance,logs,server,tasks,tests}.rs`、`src/services/{mod,settings,devices,display,projection,update,announcements}.rs`、`tests/{pipe,ipc_traffic_bench}.rs`（20） |
| `rust/dx-shell/` | `src/remote.rs`（EngineLink 监督、重连、Bridge 远程化） |
| `rust/dx-app/` | `src/cli/{mod,forward}.rs`、`tests/{launcher,link}.rs` |
| `rust/dx-core/` | `build.rs`、`src/{job,session}.rs` |
| `tools/bench/` | `bench.ps1`（阶段 0 改造）、`engine-ctl.ps1`、`stage9-run.ps1` |
| `docs/` | `ENGINE_PROTOCOL.md`、`ENGINE_PROTOCOL.en.md`（另有各阶段报告 STAGE20–STAGE210 与 `docs/bench/stage9/`、`docs/bench/stage26/`） |

### 7.3 修改（36 个，非基准）

`AGENTS.md`、`CHANGELOG.en.md`、`LICENSE`、`README.md`、`README.en.md`、`android/src/com/droidextend/Terms.java`、`announcements.json`、`assets/intro-{zh,en}.{svg,png}` 与 `@2x.png`、`rust/Cargo.toml`、`rust/Cargo.lock`、`rust/README.md`、`rust/README.en.md`、`rust/dx-app/{Cargo.toml,src/cli/gui.rs,src/lib.rs,src/main.rs}`、`rust/dx-core/src/lib.rs`、`rust/dx-shell/{Cargo.toml,src/gui.rs,src/lib.rs,src/winhook.rs}`、`rust/dx-shell/web/app.js`、`rust/dx-update/{src/install.rs,tests/fixtures/mock_update.rs}`、`rust/xtask/src/{autorel,build,main,release}.rs`、`tools/installer/DroidExtend.iss`、`开发日志.md`、`第三方组件许可.txt`。

### 7.4 删除

无（约束 3：不删除现有业务功能）。

### 7.5 新增依赖及引入原因（第 13 项）

- `Cargo.lock` 相对 v3.3.2 **只新增 3 个 workspace 包**：`dx-engine-protocol`、`dx-ipc`、`dx-engine`；**没有新增任何第三方依赖**。
- 新 crate 复用的都是工作区既有依赖：`dx-engine-protocol` 需 `serde`（derive）与 `serde_json`（线格式）；`dx-ipc` 用 `serde_json` 序列化信封，Win32 调用全部手写 `extern "system"` FFI（延续 `dx-core`/`dx-update` 的既有风格，未引入 `windows` crate）；`dx-engine` 用 `serde_json`、`dx-core` 等既有 crate；`dx-shell` 仍为 `serde_json` + `tao 0.38` + `wry 0.58`。
- 无异步运行时（`tokio`/`async-std`/`futures`/`smol`）——全部依赖树已核对；并发以线程、`Condvar`/`mpsc` 与命名管道 I/O 完成。

## 8. 编译、测试与回归结果（第 14 项）

### 8.1 通用验收命令（2026-12-25，`rust/`，`GIT_EXE=D:\dsh projects\.tools\git\cmd\git.exe`）

| 命令 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | PASS（阶段 9 的 `dx-engine/src/tests.rs` 注释缩进已 `cargo fmt --all` 修正后重新通过） |
| `cargo clippy --offline --workspace --all-targets -- -D warnings` | PASS（无警告） |
| `cargo test --offline --workspace` | **PASS — 53 suites；1675 passed；0 failed；6 ignored** |
| `cargo xtask verify-version` | PASS（`3.3.2, versionCode 86, 38 literals checked`） |
| `cargo xtask check` | **PASS — 53 suites；1675 passed；0 failed；6 ignored** |
| `cargo xtask build all` | exit 0（APK/UI/Engine/安装包，21:55:15–21:55:48） |

### 8.2 最终构建产物（2026-12-25 21:55）

| 产物 | 字节 | sha256 |
| --- | ---: | --- |
| `dist/DroidExtend.apk` | 162,083 | `e1caf7d63e3209ff2147c38431c29188460e419034f5ce70bad858b2fb431dce` |
| `dist/dx-app-3.3.2.exe` | 3,077,632 | `4f5ab6820bb81f505c1de627027c89a62944b3561210312487cb946fc1d7a3e1` |
| `dist/dx-engine-3.3.2.exe` | 6,123,520 | `e9062847c043709dd264ee048ac06e91a6a024f6a472466d15ca92012a2a74ae` |
| `dist/DroidExtend-Setup-3.3.2.exe` | 28,885,449 | `6b8bc5e69e35d30cbfe6a328c60241f95d3549cb5b85588c1068c16b74547c19` |

（`tools/native/DroidCapture.exe` 221,696 B 未改；`dist/` 被 `.gitignore` 忽略，不进提交。）

### 8.3 关键测试覆盖（53 suites 中的双进程相关部分）

- `dx-ipc`：13 项真实命名管道集成测试（见 §4.2）+ `metrics_bench`。
- `dx-engine`：lib **159** 项（含 `ui_disconnect_keeps_remaining_connections_counted` 等）、`main` 8 项、`tests/pipe.rs` 13 项（握手/事件/首条 hello/重复 hello/不兼容 major/draining 拒绝/断连后调用失败/真实 exe 启动握手退出/最后 UI 断开空闲退出/会话结束关闭/第二个 Engine 静默退出/半帧断连/宽限取消卡住任务）、`tests/ipc_traffic_bench.rs`（1 ignored 手动基准）、CLI 套件 `stage3_cli` 9 / `stage4_cli` 10 / `stage5_gap03_cli` 15 / `stage7_cli` 26。
- `dx-app`：lib **25** + main 1 + `tests/launcher.rs` **7**（`forwards_commands_verbatim_to_the_engine`、`version_works_without_the_engine_and_names_protocol_and_commit`、`missing_engine_reports_a_clean_error` 等）+ `tests/link.rs` 3（`link_restarts_the_engine_after_it_dies`、`link_takes_over_an_engine_that_is_already_running`、`missing_engine_executable_reports_disconnected_status`）。
- `dx-shell`：31 项 lib 测试（含 `startup_act_uses_the_engine_link_in_dual_process_mode`、连接状态/关闭状态机/单实例/主题等）。
- `dx-engine-protocol`：lib 46 项 + `tests/wire.rs` 10 项；`dx-ipc`：lib 23 项；`dx-update`：lib 59 项（4 ignored）+ e2e `failed_installer_rolls_back_and_does_not_restart` 等（更新脚本备份/回滚双 exe）。
- `xtask`：main 89 + `stage9_packaging` 27（安装器脚本含两个 exe 与 `taskkill`）+ `vdd_install_cmd` 20；版本漂移测试。
- 历史门禁节点：阶段 5 后 51 suites/1658 passed；阶段 7 后 53 suites/1666 passed；阶段 8 后 53 suites/1673 passed；阶段 9 后 53 suites/**1675 passed**/0 failed/6 ignored。

### 8.4 功能回归与生命周期实测（阶段 9 `lifecycle`，真实进程）

| 演练 | 结果 |
| --- | --- |
| Engine 崩溃 | 杀 Engine PID → UI 1,889 ms 拉起新 Engine，`resume_started=true`，4,550 ms 恢复投屏；`session_running` 真实反映（初始 `true`、崩溃后 `false`、恢复后 `true`） |
| UI 重启 | 杀 UI → Engine 存活（同 PID），新 UI 632 ms 出窗口、637 ms 接管并继续投屏；`engine_status.session_running=true` |
| IPC 残帧断连 | 第二客户端写 2 字节残帧后断开 → Engine 331 ms 内恢复服务，投屏继续，PID 不变 |
| 短命辅助连接 | 无会话下连接/断开辅助客户端后等 38 s，Engine 仍存活（验证 `ui_disconnected` 修复） |
| 空闲退出 | 停止投屏、关辅助连接、杀 UI → Engine 798 ms 退出（< 400 ms 判定 + 收尾） |
| `connectloop` 5 轮 | 5/5 完成；启动 2,105–3,885 ms、停止 351–410 ms；停止态工作集 389.5 → 388.3 MB（−1.18 MB）、线程 283 → 289（+6）、句柄 4149 → 3935（−214） |
| 设备连接/未授权/adb 不可用 | 由 `probe_device_text` 文本与 `device` 状态覆盖（`connected` 场景实测 24091RPADC · d1de99c4） |

### 8.5 未在本阶段执行（如实记录）

- 需要管理员 UAC 的**真实可视安装/升级/回滚桌面演练**：本会话为 Medium 完整性（`elevated=False`），`schtasks /Create /RL HIGHEST` 被拒绝（Access denied），无已安装副本（`%LOCALAPPDATA%\Programs\DroidExtend` 不存在），无法非交互走 UAC；阶段 9 已尝试并记录。脚本路径（安装器两 exe、`taskkill`、`apply_update.ps1` 备份/回滚）由 `dx-update` e2e 与 `xtask` 打包测试覆盖；建议在真实桌面环境手工复核一次（见 §14）。

### 8.6 真机实测（2026-12-25 晚，手机 `24091RPADC · d1de99c4`，镜像模式）

同一次最终构建（2026-12-25 21:55 的 `cargo xtask build all` 产物：`dx-app-3.3.2.exe` 3,077,632 B sha256 `4f5ab682…`、`dx-engine-3.3.2.exe` 6,123,520 B sha256 `e9062847…`，代码 `8a321c4`）在已连接的安卓手机（USB 序列号 `d1de99c4`，Xiaomi 24091RPADC，Android 17 / API 37）上实测；会话为 Medium 完整性（`elevated=False`，`gui --no-elevate --stream`），种子 `docs/bench/stage10/seed-mirror.json`（`mode=mirror`、`close_action=quit`、`auto_stream=true`），全部经真实 Engine 命名管道 `ui_act` 驱动；原始结果 `docs/bench/stage10/real-device-result.json`、引擎/共享日志 `real-device-engine.txt`、脚本 `docs/bench/stage10/real-device-test.ps1`。

| 步骤 | 结果 |
| --- | --- |
| 自动投屏（`--stream` → `autoStream`） | 3,133 ms 出流：`=== 投屏已开始：mirror 2560x1600@60 \\.\DISPLAY1 ===`，`h264_nvenc · VBR · 镜像 2560x1600@60`；`ui_snapshot` `device=24091RPADC  ·  d1de99c4`、`stat=streaming`、`session_running=true` |
| 停止（`ui_act stop`） | 272 ms，`streaming=false`、`stat=stopped`、`session_running=false` |
| 链路测速（`linkspeed`） | 10,262 ms：`链路实测: 21.85 MB/s = 174.8 Mbps（手机收到 175.1 MB / 8.0s）` → `建议码率上限不超过 131 Mbps`；当前码率 40 Mbps < 上限，设置未改 |
| 连接诊断（`diagnose`） | 2,306 ms：`adb 1.0.41`、手机 `24091RPADC  [device]  d1de99c4`、`Xiaomi 24091RPADC · Android 17 (API 37)`、端口 27183/27184 空闲 |
| 光标绘制检测（`cursorCheck`） | 255 ms：生成 `cursor-report-20261225-223916.zip`（155,706 B，位于 `run\data\diagnostics\`） |
| 再次开始（`start`） | 4,307 ms 恢复投屏，`session_running=true` |
| 窗口关闭退出（`close_action=quit` → `CloseMainWindow`） | 786 ms 内 UI 与 Engine 均退出；日志 `ui requested application shutdown (Quit)` → `ui shutdown completed` → `engine process exiting` |

说明：本轮用镜像模式（采集主屏，不依赖虚拟显示器）。非管理员会话下 VDD 设备节点未启用时，扩展屏会提示“需要管理员权限才能切换虚拟显示器设备，请以管理员身份启动 DroidExtend”（D2 方案 B 的设计：UI 自提权、Engine 继承）；阶段 9 的 `streaming`/`highfps` 已在 VDD 激活状态下用同一构建在真机上完成扩展屏投屏（§9.2），故本轮的扩展屏真机口径由阶段 9 数据覆盖。两轮真机运行（22:36 / 22:39）结果一致：首轮完成了到 `restart_stream` 的全部步骤，末步用辅助连接直接发 `ui_act quit` 不会关闭 UI（正常退出由 UI 自己的动作回复或窗口关闭触发），改为 `close_action=quit` + 关闭窗口后通过。

## 9. 拆分前后体积与资源占用对比（第 15 项）

### 9.1 体积

| 产物 | 阶段 0（单进程 v3.3.2） | 阶段 9/10（双进程 3.3.2） | 变化 |
| --- | ---: | ---: | ---: |
| UI exe（`DroidExtend.exe` / `dx-app-3.3.2.exe`） | 5,780,992 B | 3,077,632 B | −2,703,360 B（−46.8%） |
| Engine exe（`DroidExtend.Engine.exe` / `dx-engine-3.3.2.exe`） | —（不存在） | 6,123,520 B | 新增 |
| 双 exe 合计 | 5,780,992 B | 9,201,152 B | +3,420,160 B（+59.2%） |
| 安装包（`DroidExtend-Setup-3.3.2.exe`） | 28,364,474 B | 28,885,449 B | +520,975 B（+1.84%） |
| APK（`DroidExtend.apk`） | 162,083 B | 162,083 B | 0 |
| `DroidCapture.exe` | 221,696 B | 221,696 B | 0 |

（安装包体积增量主要来自第二个 exe 的压缩后体积 + 更新脚本/安装器改动；APK 与 native 助手未改。）

### 9.2 资源（`docs/bench/stage9/final/`，2×5 s 中位数；阶段 0 基线 `docs/bench/stage20/`）

| 场景 | 版本 | 工作集 (MB) | 私有提交 (MB) | CPU 均值 | CPU 中位 | 线程 | 句柄 | 启动 (ms) | 出流/就绪 (ms) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| idle | 阶段 0 单进程 | 363.10 | 199.43 | 0.164% | 0.135% | 256 | 3545 | 147 | — |
| idle | 阶段 9 双进程 | **364.19** | **205.00** | **0.126%** | 0.08% | 272 | 3832 | 1413 | — |
| connected | 阶段 9 | 366.14 | 203.32 | 0.175% | 0.16% | 273 | 3833 | 1420 | 1532 |
| streaming | 阶段 0（附着长期实例） | 164.31 ¹ | 421.08 | 0.303% | 0.23% | 329 | 4568 | — | — |
| streaming | 阶段 9（全新进程） | 434.04 ¹ | 323.72 | **0.301%** | 0.18% | 333.5 | 4475 | 1511 | 5667 |
| highfps | 阶段 9 | 442.36 | 363.20 | 0.42% | 0.46% | 330.5 | 4477 | 1453 | 5641 |
| highfps-warm | 阶段 9（同实例停后再启） | 443.00 | 365.67 | 0.30% | 0.26% | 331 | 4401.5 | 1404 | 3161 |

¹ 两者**不可直接横比**：阶段 0 `streaming` 附着在长期运行实例上（WebView2 已回收，115.44 MB），阶段 9 为全新进程（WebView2 326.41 MB）；CPU/线程/句柄可比：0.303% → 0.301%、329 → 333.5、4568 → 4475。`idle` 是同条件（全新进程 + 新 WebView2 配置）的公平对比。

- 分进程工作集（MB，阶段 9 final）：idle = UI 27.23 + Engine 14.97 + WebView2 321.98；connected = 27.26 + 14.91 + 323.97；streaming = 32.06 + 17.14 + 326.41 + DroidCapture 51.09 + conhost 7.34；highfps = 32.04 + 17.31 + 325.94 + 59.71 + 7.35；warm = 25.02 + 17.78 + 331.71 + 61.14 + 7.36。
- 启动 147 → 1413 ms：UI 先启动 Engine 并等 `Ready`/`hello` 再建窗口（阶段 5 起的既有设计；`gui.rs:233-262` 第 3 步 `EngineLink::start` → 第 4 步建窗口）；出流约 4.2–5.7 s（阶段 0 无对照口径）。
- 两轮重复性（round1/round2 为 00:20 构建）：idle 362.64/362.12/364.19 MB；streaming 435.17/435.13/434.04 MB；highfps 446.31/444.45/442.36 MB；三轮趋势一致。
- **瓶颈分析**：内存大头是 WebView2（~322–332 MB，占 idle 工作集约 89%）；新增 Engine 进程仅 14.9–17.8 MB（~4.5%）；CPU 主力是 `DroidCapture`（highfps 时份额 0.58%，总 0.42–0.60%，含全机其他进程）；IPC 延迟 p50 0.23–1.4 ms、p99 ≤ 2.2 ms，对 60–120 fps 的控制面无感知；启动增量 1.27 s 来自 Engine 启动+握手（无优化必要，但若需可并行预建窗口，属独立项目）。
- **优化建议**（非本任务必须）：WebView2 内存（延迟加载/回收策略）收益最大；Engine 启动可与窗口预创建并行；`DroidCapture` 为 CPU/内存热点，可评估零拷贝路径；IPC 指标 10 Hz 可降到 5 Hz 对用户无感（当前 0.27 Mbit/s 可忽略）。

### 9.3 IPC 延迟、吞吐与队列（任务 v2 §11 指标；阶段 6 基准 `docs/bench/stage26/`）

| 指标 | 实测 |
| --- | --- |
| 单向事件 `Event::Metrics`（285 B） | p50 232.3 µs，p99 498.8 µs |
| `UiSnapshot` 请求/响应（3,091 B 信封）10 Hz | p50 417.9 µs，p99 773.9 µs |
| 真实 Engine `ui_snapshot`（3,138 B） | p50 1,397.5 µs，p99 2,182.7 µs |
| 真实 Engine `engine_status`（350 B） | p50 401.7 µs |
| 混合请求微基准 | p50 354 µs，p99 639 µs |
| 10 Hz 混合吞吐 | ≈ 34 KB/s（0.27 Mbit/s） |
| 队列/丢弃 | `max_event_queue=256`、pending 64、连接 2；基准 0 dropped / 0 coalesced / 0 timeout |

## 10. 尚未完成事项与已知风险（第 16 项）

| 项 | 状态 | 说明 / 缓解 |
| --- | --- | --- |
| 真实 UAC 可视安装/升级/回滚桌面演练 | 未执行（阶段 9 尝试被拒、阶段 10 同样无法提权） | 需在管理员桌面手工执行 `DroidExtend-Setup-3.3.2.exe` 安装、覆盖升级、`apply_update.ps1` 失败回滚（制造非 0 退出码）；脚本路径已有 `dx-update` e2e、`xtask` 打包测试覆盖；不影响代码验收 |
| `highfps-warm` 温配置 | 实测无温配置红利（443.00 MB vs 冷 442.36 MB） | 报告已注明；非缺陷 |
| `streaming` 与阶段 0 基线横比 | 条件不同（附着长期实例 vs 全新进程） | 已在 §9.2 注明，只用同条件 `idle` 对比与 CPU/线程/句柄对比 |
| UI 崩溃后会话恢复 | Engine 继续运行；Engine 崩溃后需 `start` 才恢复投屏（`resume_started=true`，4.55 s） | 设计如此（会话在 Engine 内；Engine 重启后不自动重放上次会话，避免不可控自动重连）；用户/前端可重新点击开始 |
| adb 环境 | 本机 `adb start-server` 因 `%TEMP%\adb.log` 权限失败，改用 WMI `adb nodaemon server`；应用关闭时会 `adb kill-server` | 环境问题，非产品缺陷；阶段 9 脚本已做预检 |
| 安装包中的引擎与 UI 版本一致性 | `build all` 已按最终代码重建（21:55） | 安装包 28,885,449 B，sha 见 §8.2；阶段 9 报告的 00:21 安装包已被本次重建取代 |
| Engine 崩溃后 UI 自动重连投屏 | 不做自动重投（需用户/前端 `start`） | 与 D5/D7 一致；若未来需要，应作为独立功能评审 |
| 协议层诊断请求未迁移 | `diagnostic_linkspeed`、`diagnostic_cursor_check` 在 `rust/dx-engine/src/engine.rs:554-555` 仍返回 `not_migrated`；对应 UI 功能走 `ui_act`（`linkspeed`/`cursorCheck`，`app.rs:4576-4577`）正常 | 阶段 5 迁移 Bridge 动作时未把这两个专用协议请求接上；本阶段只做验收与文档，未改行为；后续可在 `engine.rs` 接线到同一 `tools::task_linkspeed`/`task_cursor_check` |
| 真机实测口径 | 2026-12-25 晚通过（§8.6，镜像模式，非管理员） | 非管理员会话下 VDD 设备节点未启用时扩展屏提示需管理员启动（D2 设计）；扩展屏真机由阶段 9 同构建数据覆盖（§9.2） |

## 11. ADR 与决策记录（第 17 项，D1–D10 最终结论）

| 决策 | 最终结论 | 理由与落地 |
| --- | --- | --- |
| D1 协议/传输 | 新建 `dx-engine-protocol` 与 `dx-ipc`；`dx-protocol` 不承载 UI↔Engine | 协议与传输独立于业务与 PC↔Android 线协议；`cargo tree` 证明分层 |
| D2 权限 | 方案 B：UI 保持管理员（`ensure_elevated`），Engine 随 UI 继承令牌；notify helper 走 Explorer 令牌；管道 DACL 仅当前 SID + 对端 PID/SID 校验 | 避免为 Engine 单独提权/UAC 二次弹窗；安全边界由管道 ACL 与对端校验保证（§13）；方案 A 未采用 |
| D3 进程入口 | `DroidExtend.exe` 保留 CLI 与 notify helper；`DroidExtend.Engine.exe` 独立入口（`--version`/`--help`/`--pipe`/`--data-dir` 等） | UI 参数分类转发（`classification_separates_local_and_forwarded_commands`），`--version` 本地回答 |
| D4 设置写入 | Engine 是 `settings.json` 唯一写入者 | UI 经 `settings_*`；`settings_update_rejects_unknown_keys_without_writing` 等测试保证原子校验 |
| D5 生命周期 | Engine 每用户会话单实例；UI 正常退出无会话 400 ms / 有会话 30 s 宽限；不靠 Job 强杀 | 阶段 7 状态机、阶段 9 `lifecycle` 实测 |
| D6 更新 | 更新检查/下载/安装脚本归 Engine；安装器停两个 exe；失败回滚双 exe | `dx-update` 仅在 Engine 依赖树；`apply_update.ps1` 备份/恢复 |
| D7 视频通道 | 不引入共享内存/预览通道；视频帧走既有 TCP 通道，IPC 只控制面 | 阶段 6 基准（§5.2）：10 Hz 控制面 0.27 Mbit/s vs 视频 8.5 Mbit/s |
| D8 基准 | 同一 `bench.ps1` 复测；数据入库 `docs/bench/stage9/` | 阶段 9 补齐 connected/highfps/connectloop + lifecycle；同条件复测 idle |
| D9 版本 | 应用版本统一（`Cargo.toml`/verify-version 38 处）；协议版本独立 1.0 | `xtask verify-version` PASS；协议常量与文档由 `check_protocol_versions` 校验 |
| D10 推进方式 | 先抽 Service 层（阶段 4）、再切 IPC（阶段 5） | 每阶段独立提交、独立门禁，可回退（§15） |

## 12. 基准原始数据与复测脚本（第 18 项）

- **阶段 0 基线**：`docs/bench/stage20/{idle,streaming}/{env,samples,summary}.json` + `seed-settings.json`；脚本 `tools/bench/bench.ps1`（阶段 0 提交）；关键数字见 §9.2。
- **阶段 9 复测**：`docs/bench/stage9/final/`（58 文件：各场景 `env.json`/`samples.json`/`summary.json`，`highfps-warm/{launch,warm,summary}`，`connectloop/{launch,cycle1..5-{streaming,stopped},summary}`，`lifecycle/{launch,summary}`，`compare.json` 85,223 B）；重复性数据 `docs/bench/stage9/round1/`、`round2/`（各 54 文件）；种子 `docs/bench/stage9/seed-{idle,connected,streaming,highfps,connectloop}.json`。
- **真机实测**：`docs/bench/stage10/{seed-mirror.json,real-device-test.ps1,real-device-result.json,real-device-engine.txt}`（连接手机 `d1de99c4`，镜像模式，非管理员；步骤与数字见 §8.6）。
- **脚本**：`tools/bench/bench.ps1`（进程树逐秒采样、2×5 s、1000 ms；`-Launch` 复制 UI/Engine/助手、建 adb/ffmpeg 联接、`-WaitStreaming`/`-WaitConnected` 超时抛错）；`tools/bench/stage9-run.ps1`（一键跑 idle/connected/streaming/highfps/highfps-warm/connectloop/lifecycle 并生成 `compare.json`；WMI 起 adb daemon 预检；`-OutDir` 须在仓库内、`-WorkDir` 须在仓库外）；`tools/bench/engine-ctl.ps1`（真实命名管道客户端 + CLI）。
- **复现**：

```powershell
cd D:\dsh projects\droid-extend\rust
cargo xtask build all
cd ..
powershell -NoProfile -ExecutionPolicy Bypass -File tools\bench\stage9-run.ps1 `
  -WorkDir D:\dx_bench_runs\stage9_recheck -OutDir D:\dsh projects\droid-extend\docs\bench\stage9\recheck
```

（脚本会自动启动 adb daemon、逐场景构建/等待/采样并把原始数据写回 `docs/bench/stage9/recheck/`；`compare.json` 内嵌阶段 20 基线。）

真机实测（需连接安卓手机且 USB 调试已授权；非管理员会话走镜像模式，无需虚拟显示器）：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File docs\bench\stage10\real-device-test.ps1 `
  -WorkDir D:\dx_bench_runs\real11
```

（脚本默认使用同目录的 `seed-mirror.json`（`mode=mirror`、`close_action=quit`、`auto_stream=true`），结果为 `<WorkDir>\real-device-result.json`；归档的 `real-device-engine.txt` 是该次运行的 `run\data\DroidExtend.log` 副本。）

## 13. 权限模型验证记录（第 19 项）

- **采用方案 B，不采用方案 A**（任务 v2 §15.19 的“若采用方案 A”条件不成立，无方案 A 验证项）。方案 B 的落地与验证：
  - UI 自提权：`dx-core/src/win.rs:255 ensure_elevated(args)`（`ShellExecuteW "runas"`），`--no-elevate`/`DX_NO_ELEVATE=1` 仅测试/预览用；`dx-app/src/cli/mod.rs:225 elevate_early` 是唯一入口。
  - Engine 继承：UI 经 `dx-shell/src/remote.rs:165 fn spawn()` 使用 `Command::new(exe)`（`CREATE_NO_WINDOW`），子进程继承 UI 的管理员令牌 → Engine 与服务在同一会话以同权限运行；无独立 UAC。
  - 通知助手：`spawn_notify_helper`（`dx-core/src/win.rs:276`）从 Explorer/当前进程令牌启动 `DroidExtend.exe notify --title --body` 隐藏子命令（非管理员路径走 `dx-shell::show_balloon`）。
  - IPC 边界：`dx-ipc/src/transport.rs:666 create_security_descriptor` 生成仅当前用户 SID 全权的 DACL + `PIPE_REJECT_REMOTE_CLIENTS`；`query_peer`（:358）以 `OpenProcessToken`/`GetTokenInformation(TokenUser)` 校验对端 SID；`server_peer`（:398）/`client_peer`（:412）；真实管道测试 `snapshot_round_trip_and_peer_identity` 断言对端 PID/SID。
  - CLI 转发：`dx-app/tests/launcher.rs::forwards_commands_verbatim_to_the_engine` 与 `classification_separates_local_and_forwarded_commands` 验证 UI 不复制 Engine 业务逻辑（约束 19）。
  - 未做/限制：跨用户拒绝连接的真实双账户测试未做（同一会话内以 SID 校验与管道 ACL 实现）；本机单用户环境。

## 14. 后续建议（第 20 项）

- **UI 重设计 / WinUI 3 评估**：作为独立项目立项（本任务明确不在范围）；当前前端 `web/app.js` 与 Bridge 契约原样保留。
- **桌面手工复核**：在管理员桌面执行一次可见的安装 → 升级 → 失败回滚演练，并记录结果（补齐 §8.5 唯一未执行项）。
- **WebView2 内存**：占 idle 工作集约 89%，是后续优化最大收益点；Engine 仅 4.5%。
- **`DroidCapture` CPU**：highfps 时 CPU 份额最高，可评估零拷贝/GPU 路径。
- **协议演进**：同 major 内可增字段/能力；任何 wire 不兼容改动需升 major 并成对发布（`ENGINE_PROTOCOL.md` 为冻结基线）。
- **发版**：按用户规则未来发版走 pre-release；本轮用户指示“做完不发布”，未执行 `xtask release`。
- **性能脚本**：`stage9-run.ps1` 可作为回归基准；若纳入 CI，需固定机器与手机在线，并接受 ~3 分钟耗时。

## 15. 回退提交与验收结论

### 15.1 回退点（`git log --oneline v3.3.2..HEAD`）

| 阶段 | 提交 | 回退方式 |
| --- | --- | --- |
| 阶段 0 审计/基准 | `ddffe22`（`docs(stage20)`） | 回退到 `35c50ca`（v3.3.2） |
| 阶段 1 架构 | `bcd7c15`（`docs(stage21)`） | 回退到 `ddffe22` |
| 阶段 2 协议 | `e20ba00`（`feat(protocol)`） | 回退到 `bcd7c15` |
| 阶段 3 IPC | `423e94b`（`feat(ipc)`） | 回退到 `e20ba00` |
| 阶段 4 Engine | `da92e2f`（`feat(engine)`） | 回退到 `423e94b` |
| 阶段 5 UI Bridge | `324cddf` | 回退到 `da92e2f` |
| 阶段 6 视频通道 | `430806d`（`docs(stage26)`） | 回退到 `324cddf` |
| 阶段 7 生命周期 | `6acad74` | 回退到 `430806d` |
| 阶段 8 构建更新 | `19c974c` | 回退到 `6acad74` |
| 阶段 9 性能 | `098e488` | 回退到 `19c974c` |
| 许可证（独立） | `cf6d2cc` | 可单独 revert |
| 阶段 10 报告 | 本提交 | 只含文档/格式化，可单独 revert；`dist/` 未入库 |

每个阶段一个可回退提交或小步提交，互不混合（`7636a99` 公告为无关维护提交）。

### 15.2 验收结论

- **架构**：通过（独立进程、唯一公共协议、`dx-ipc` 与业务分离、`dx-shell` 不再依赖业务 crate、Engine 不依赖 UI/WebView）。
- **功能**：通过（设备/显示/采集/编码/传输/输入/Session/日志/设置/更新修复/公告/托盘通知/自启动/单实例/安装包双 exe 保留；真机实测镜像模式通过，见 §8.6；桌面可视安装演练未执行，见 §8.5；协议层两个专用诊断请求仍 `not_migrated`，UI 侧同功能可用，见 §10）。
- **稳定性**：通过（Engine 崩溃不拖垮 UI、UI 崩溃 Engine 存活并被新 UI 接管、不产生重复 Engine、IPC 断开正确失败或恢复、队列/线程有界、无明显泄漏）。
- **工程**：通过（独立编译、统一构建、协议与生命周期测试、回归 1675 passed、安装包部署两个 exe；权限模型按 D2 方案 B 落地并有验证记录；无未评审异步运行时/新依赖；无帧过 IPC）。
- **下一步**：任务 0–10 全部完成；在用户请求时再发版（按 pre-release 规则）；真实 UAC 安装演练与 UI 重设计作为后续独立事项。

---

*阶段 10 报告由 AI 编码代理随验收结果撰写；报告内容均为命令输出与原始数据实测，未使用估算值。*
