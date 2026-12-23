# 阶段 1：目标架构与边界定义

> 依据：《DroidExtend 双进程拆分与接口设计阶段任务（修订版 v2）》§3、阶段 0 审计 [STAGE20_DUAL_PROCESS_AUDIT.md](STAGE20_DUAL_PROCESS_AUDIT.md)（main @ ddffe22，ADR D1–D10 冻结）。英文版：[STAGE21_ARCHITECTURE.en.md](STAGE21_ARCHITECTURE.en.md)。
> 本文档是阶段 2–8 的实现基线；与 v2 的差异集中记录在 §5（D3 细化）和 §11（风险）。

## 1. 目标与范围

- 把当前单进程 `DroidExtend.exe` 拆成 **UI 进程**（`DroidExtend.exe`，Tao + Wry/WebView2 + 现有前端）与 **Engine 进程**（`DroidExtend.Engine.exe`，设备/显示/采集/编码/传输/输入/会话/设置/更新/诊断），两者只通过 `dx-engine-protocol`（强类型消息）+ `dx-ipc`（Windows Named Pipes）通信。
- 视频帧、触摸数据不走 IPC；UI 只拿状态与指标（约 10 Hz 量级）。
- 保留全部现有用户功能、Bridge 命令名与参数、设置 schema、通知 helper、单实例、自启动命令、更新与安装流程、`DroidExtend.exe` 的 CLI 入口语义。
- 不在阶段 1 改业务代码。

## 2. 目标架构图

```text
┌──────────────────────────── DroidExtend.exe（UI 进程，管理员，D2 方案 B）────────────────────────────┐
│  前端页面（HTML/JS，dx-shell/assets；window.pywebview.api 由 shim.js 映射到 Bridge）                 │
│      │ Bridge 命令（30 个 act / 33 个 set 字段，名称与返回结构保持不变）                             │
│      ▼                                                                                              │
│  dx-shell：Tao 窗口/消息、Wry/WebView2、自定义标题栏、托盘、通知(balloon)、单实例、关闭状态机         │
│  dx-app::cli::gui：UI 状态、表单、日志、页面文本、Engine 连接状态；不再直接调用业务 crate              │
│  dx-app::win：启动自提权（elevate_early）、Explorer 令牌通知 helper、message_box、shell_open          │
│  dx-app::cli::notify：隐藏 notify 子命令（通知 helper 入口）                                         │
│  本地职责：testNotify、open_url/open_dir、doc、saveLog、answer 弹层、privacy/acceptTerms 文本、quit    │
└───────────────┬───────────────────────────────────────────────────────────▲──────────────────────────┘
                │ dx-ipc client（Named Pipe：\\.\pipe\DroidExtend.Engine.<用户SID>）        │
                │ 帧：u32 LE 长度 + JSON；握手/请求/响应/事件，request_id 关联，seq 单调   │
┌───────────────▼───────────────────────────────────────────────────────────┴──────────────────────────┐
│ DroidExtend.Engine.exe（Engine 进程，随 UI 提权，每用户会话单实例，D2/D5）                           │
│ dx-engine 入口：加载配置与日志(带进程名/PID) → 单实例 mutex → 初始化服务 → IPC server → Ready        │
│   Application Services                                                                              │
│     DeviceService(dx-device + adb)      DisplayService(dx-display + VDD/PNP)                         │
│     ProjectionService(dx-session + dx-media + dx-input)                                             │
│     SettingsService(dx-core settings，settings.json 唯一写入者)                                     │
│     UpdateService(dx-update + 公告)     EngineStatusService(模块/任务/诊断/快照 rev)                 │
│   IPC handler / 任务表（有界、可取消、超时）/ 事件发布                                              │
│   Engine 侧 CLI（device/proto/session/display/media/input/help/--help/--version/--fix-display…）      │
└───────┬──────────────────────────────────────────────────────────────────────────────────────────────┘
        │ 子进程与系统资源（仅 Engine 持有）
        ├─ DroidCapture.exe（tools/native，采集+编码）→ stdout 管道 ──┐
        ├─ FFmpeg（软编/回退，dx-media/src/ffmpeg.rs）→ stdout 管道 ───┤→ adb reverse → 手机端（帧不过 IPC）
        ├─ adb（dx-device）→ 设备/端口转发/安装 APK 等
        ├─ VDD / PNP / PowerShell 修复脚本（dx-display、dx-update、dx-device）
        ├─ 安装器 DroidExtend-Setup-*.exe（更新时由 Engine 分离启动后两进程退出，D6）
        └─ 文件：settings.json（唯一写者）、公告缓存/状态、Engine 日志、更新下载目录
```

## 3. 进程职责表

| 领域 | UI 进程（DroidExtend.exe） | Engine 进程（DroidExtend.Engine.exe） | 依据 |
| --- | --- | --- | --- |
| 窗口/WebView2/前端 | Tao 生命周期、Wry、自定义标题栏、页面路由、Bridge、shim.js | — | v2 §3 A/B |
| 托盘、通知 | 托盘图标、气泡、Explorer 令牌 helper、`notify` 子命令、公告弹窗/红点/一键已读、更新提示 | 产生公告/更新/任务事件，写通知去重状态 | 3.3.1/3.3.2 既有行为保持 |
| 单实例 | `Local\DroidExtend.SingleInstance`（+`DX_INSTANCE_SUFFIX`），激活已有窗口 | `Local\DroidExtend.Engine[.<suffix>]` 互斥 + 管道名身份 | D2/D5 |
| 权限 | 启动时一次 UAC 自提权（`elevate_early`），以同令牌启动 Engine | 不自行 `runas`；管道 ACL 当前用户 + PID/SID 校验 | D2 方案 B |
| 自启动 | 管理计划任务 `DroidExtend.exe gui --minimized --stream`（命令不变） | — | v2 §10、D2 |
| 设备/ADB | 只显示设备 DTO | DeviceService：发现、连接、APK 安装、USB 驱动、诊断、linkspeed | v2 §3 B |
| 虚拟显示器 | 只显示状态与位置/分辨率选项 | DisplayService：attach/detach、VDD 启停、孤儿清理、自愈/修复、`--fix-display` | v2 §3 B |
| 采集/编码/传输/会话 | 只显示会话状态与指标 | ProjectionService：Session、DroidCapture/FFmpeg 子进程、adb reverse、输入注入 | 审计 §6 |
| 输入控制 | 只显示开关 | ProjectionService/dx-input：触摸反控、鼠标绘制参数 | v2 §3 B |
| 设置 | 读取快照、收集用户修改并通过 IPC 提交；只保留展示所需纯类型 | SettingsService：`settings.json` 唯一读写者、校验、迁移、重置、变更事件 | D4 |
| 更新/公告 | 展示、确认弹层、调用检查/安装、`testNotify` 本地通知、公告已读/弹窗 UI | UpdateService：检查、下载、校验、安装协调（停会话→启动安装器→退出）、公告拉取/缓存/可见性/已读状态 | D6 |
| 日志 | 自己的日志（`DroidExtend.log`）+ 读取 Engine 日志/诊断 DTO；`saveLog` 保存 | 自己的日志（`DroidExtend.Engine.log`，带 PID/启动时间/版本）+ 内存环形缓冲 | v2 §4/§7 |
| CLI | 仅 `gui`（含隐式/默认）、`notify` 本地执行；其余参数透明转发给 Engine exe（见 §5） | 承载 business CLI 子命令与 `--help/--version/--fix-display` 等 | D3 细化 |
| 进程编排 | 启动/连接/重连/退出协调，展示 Engine 状态（未启动/启动中/已连接/断开/重启中/不兼容） | Ready/Shutdown 状态机、任务取消、宽限期（D5）、崩溃后资源清理 | v2 §9 |

## 4. Crate 归属与依赖方向

| Crate | 归属 | 依赖（目标状态） | 说明 |
| --- | --- | --- | --- |
| `dx-core` | Engine 基础（UI 仅用纯类型） | serde、serde_json | UI 只允许 `VERSION`/`STAGE`/`i18n`/`NotifyKind`/`clock` 等纯类型；`settings`/`log`/`paths` 归 Engine（阶段 5 逐个确认引用） |
| `dx-protocol` | Engine | dx-core | 设备线协议，不动、不加入 UI↔Engine 消息（D1） |
| `dx-device` `dx-display` `dx-media` `dx-input` `dx-session` `dx-update` | Engine | 现有依赖 | 保持模块化；只有 Engine 链接 |
| `dx-engine-protocol`（新） | 公共协议层 | serde、serde_json | envelope/requests/responses/events/errors/dto/version/capabilities；不含业务实现、不依赖 UI/窗口 |
| `dx-ipc`（新） | 公共传输层 | dx-engine-protocol、手写 Win32 FFI（std） | Named Pipes client/server、framing、pending、events、limits；不含业务规则 |
| `dx-engine`（新） | Engine | 业务 crate、dx-engine-protocol、dx-ipc | Service 层 + IPC server + Engine CLI + 守护进程入口（bin 目标 `dx-engine`，打包为 `DroidExtend.Engine.exe`，见 §11） |
| `dx-shell` | UI | dx-core（纯类型）、dx-engine-protocol、dx-ipc client；tao、wry | 移除 dx-session、dx-update、dx-core 业务部分 |
| `dx-app` | UI | dx-shell、dx-core（纯类型）、dx-engine-protocol、dx-ipc client | 最终不再依赖 dx-session/dx-update/dx-device/dx-display/dx-media/dx-input/dx-protocol |
| `xtask` | 构建发布 | dx-core（版本） | 增加 UI/Engine/完整构建、版本字面量与双 exe 校验 |

```text
                 ┌────────────────────────────────────────────┐
                 │ dx-engine-protocol (serde + serde_json)    │
                 └──────────────┬─────────────────┬───────────┘
                                │                 │
                         ┌──────▼─────┐    ┌──────▼──────┐
        dx-ipc client ◄──┤   dx-ipc   ├───►│ dx-ipc srv  │
        (UI)             └──────▲─────┘    └──────▲──────┘
                               │                 │
   ┌───────────────────────────┴──┐   ┌──────────┴──────────────────────────────┐
   │ dx-app → dx-shell            │   │ dx-engine                               │
   │  (Tao/Wry/WebView2/tray/IPC) │   │  Services + IPC handlers + CLI          │
   └──────────────────────────────┘   └───┬────────┬────────┬────────┬──────────┘
                                          │        │        │        │
                              dx-device, dx-display, dx-media, dx-input,
                              dx-session, dx-update, dx-protocol → dx-core
```

依赖规则（阶段 5/10 用 `cargo tree` 与 xtask 检查验证）：

1. `dx-app`、`dx-shell` 的 normal 依赖树中不得出现 `dx-session`、`dx-update`、`dx-device`、`dx-display`、`dx-media`、`dx-input`、`dx-protocol`、`dx-engine`。
2. `dx-engine` 的依赖树中不得出现 `dx-shell`、`tao`、`wry`、`webview2`。
3. `dx-engine-protocol` 不依赖任何业务 crate、窗口库或 IPC 实现；`dx-ipc` 不依赖业务 crate。
4. 新增依赖仅限 std + 现有手写 Win32 FFI；不引入 tokio/async-std/windows crate 全家桶（需评审才可改）。

## 5. CLI 归属：D3 细化（阶段 1 定稿）

现状：`dx-app/src/cli.rs` 除 `gui`、`notify` 外，还把 `device`、`proto`、`session`、`display`、`media`、`input`、`--fix-display`、无参数 stage-1 启动（`--json` 等）作为子命令就地执行，并直接链接 dx-device/dx-display/dx-media/dx-input/dx-session/dx-update/dx-protocol。这与 v2 §3 的两条要求冲突：① `dx-app` 属 UI，依赖方向只有 `dx-engine-protocol + dx-ipc client`；② D3 要求 `DroidExtend.exe` 保留全部 CLI 子命令并照常工作。

定稿方案（同时满足 ①②）：

- 业务 CLI 模块（`device.rs`、`display.rs`、`input.rs`、`media.rs`、`proto.rs`、`session.rs` 及 `cli.rs` 中的 stage-1 启动/`--json`/`--fix-display` 分发）从 `dx-app` 迁到 `dx-engine`（Engine 侧 CLI），`DroidExtend.Engine.exe` 带这些子命令直接执行（Engine 链接业务 crate 合乎规则）。
- `DroidExtend.exe` 本地只保留：隐式 GUI / `gui` 子命令、隐藏 `notify` 子命令。遇到 `--fix-display` 时先在 UI 入口做既有提权判断（`--json`/`--no-box` 保持不弹 UAC），然后转发。
- 其余参数（`device ...`、`proto ...`、`session ...`、`display ...`、`media ...`、`input ...`、`help ...`、`--help`、`--version`、`--json`、`--fix-display`、未知子命令等）由 UI 透明转发给同目录的 Engine 可执行文件：同参数、继承 stdio、等待退出、透传退出码；stdout/stderr 文本与现在一致（usage 文本保留 `dx-app` 字样以兼容现有测试和文档）。
- Engine 可执行文件定位：`DX_ENGINE_EXE` 环境变量（测试/开发）→ 同目录 `DroidExtend.Engine.exe` → 同目录 `dx-engine.exe`（开发构建）。找不到时在 stderr 报明确错误并返回非零退出码。
- 测试迁移：`stage3_cli.rs`、`stage4_cli.rs`、`stage5_gap03_cli.rs` 移到 `dx-engine/tests`（BIN 改为 Engine 构建产物）；`stage7_cli.rs` 中 CLI 部分同理；`dx-app/tests` 新增转发测试（参数分类、环境变量覆盖、退出码/输出透传）。
- 回退：该细化在阶段 4 与“服务层搬迁”分两次提交；若需要回退到“CLI 留在 UI”，回退该提交即可恢复 dx-app 直接执行 CLI（临时接受 UI 链接业务 crate）。

## 6. 关键数据与资源所有权

| 资源 | 所有者 | 说明 |
| --- | --- | --- |
| `%LOCALAPPDATA%\DroidExtend\settings.json` | Engine（SettingsService 唯一写） | UI 启动取快照；`set`/`save_settings`/`resetSettings` 通过 IPC；Engine 写成功后发布新快照/事件；UI 不落盘 |
| 公告缓存与已读状态、自动检查计时 | Engine（UpdateService） | 公告拉取、可见性、已读/关闭、去重状态；快照带 `announcements` DTO；前端红点/弹窗/一键已读/Windows 通知文案由 UI 依据事件与快照展示 |
| 更新检查结果、下载文件、安装器握手 | Engine | 安装器由 Engine 分离启动；UI 只展示进度/错误并提供确认；`upd`/`ask` 状态由 Engine 快照给出，UI 的确认通过请求回传 |
| 日志 | 各自进程 | UI：`DroidExtend.log`；Engine：`DroidExtend.Engine.log`；行内带进程名/PID；UI 诊断可读取 Engine 日志 DTO |
| 子进程（DroidCapture/FFmpeg/adb/PowerShell/安装器） | Engine | 仅 Engine 创建与回收；UI 不持有句柄；同名清理在 Engine 内完成 |
| VDD/PNP 驱动、adb reverse 端口、输入注入 | Engine | 启动/停止/清理都由 Engine 服务负责；UI 只发请求 |
| 托盘图标、通知、窗口、WebView2 | UI | 不进入 Engine 依赖树 |
| 计划任务 | UI 管理 | 命令保持 `DroidExtend.exe gui --minimized --stream`；Engine 不注册计划任务 |
| 单实例对象与管道名 | UI：`Local\DroidExtend.SingleInstance`；Engine：`Local\DroidExtend.Engine` + `\\.\pipe\DroidExtend.Engine.<SID>` | `DX_INSTANCE_SUFFIX` 同时作用于两者与管道名（并行预览/测试） |

## 7. 协议边界（阶段 2/3 的输入）

- 信封：`protocol_version`（1.0）、`request_id`（连接内唯一）、`kind`（Request/Response/Event）、`payload`；可选 `task_id`、`seq`、`timestamp`。
- 请求分组（按服务）：`engine.hello`（版本+能力协商）、`engine.status`、`engine.shutdown`、`settings.get/update/reset`、`device.list/refresh/diagnose/install_apk/usb_driver`、`display.attach/detach/vdd_on/vdd_off/install/uninstall/cleanup_orphans/fix`、`session.start/stop/state`、`update.check/install/announcements.check/read`、`diagnostic.linkspeed/cursor_check`、`logs.get`。
- 响应：`Ok`（携带 DTO）、`Err`（稳定错误码 `InvalidArgument/NotFound/Busy/Permission/Resource/Ipc/Internal/VersionIncompatible/Cancelled/Timeout` + 结构化 context，不泄露路径/凭据）；长任务返回 `task_id`，进度与终态走事件；写操作带幂等键或按 `task_id` 去重；取消用显式 `Cancel` 请求。
- 事件（每连接单调 `seq`）：`engine.state`、`task.state/progress`、`device.changed`、`display.changed`、`session.state`、`metrics`（允许合并，带最新值）、`update.state`、`announcements.changed`、`log.appended`（有界环形/合并）、`ask.changed`。状态变化与任务终态不可丢；断线期间由带 `rev` 的快照恢复；`seq` 不连续或 `rev` 过期时 UI 重新拉快照。
- Bridge 30 个 act 的归属（阶段 5 映射表，名称与返回不变）：

| Bridge act | 归属 | Engine 请求 / 说明 |
| --- | --- | --- |
| `set`、`save_settings`、`resetSettings` | Engine | `settings.update` / `settings.reset`；UI 仍以当前 `SET_FIELD_NAMES` 校验字段名 |
| `start`、`stop`、`autoStream` | Engine | `session.start` / `session.stop` / 设置+自动投屏流程 |
| `installDriver`、`uninstallDriver`、`vddOff`、`cleanupOrphans` | Engine | `display.*` |
| `installUsbDriver`、`installApk`、`diagnose`、`linkspeed` | Engine | `device.*` / `diagnostic.linkspeed` |
| `cursorCheck` | Engine | `diagnostic.cursor_check`（tools.rs 的 `Ctx` 逻辑随编排迁入服务） |
| `checkUpdate`、`installUpdate` | Engine | `update.check` / `update.install` |
| `checkAnnouncements`、`readAnnouncement` | Engine | `update.announcements.check` / `read` |
| `privacy`、`acceptTerms` | Engine | `settings.update`（`privacy_accepted`） |
| `answer` | Engine（待阶段 4 确认） | 目前是 GUI 问答队列；若提问来自 Engine 任务（如更新/驱动确认），改为 `task.answer` 请求；纯 UI 确认留在本地 |
| `log`、`saveLog` | UI（+Engine 日志 DTO） | 本地日志缓冲；Engine 日志随快照/事件同步 |
| `open_url`、`open_dir`、`openDir` | UI | 本地 `shell_open`；`open_url` 保留 `URL_ALLOW_PREFIXES` 校验；若需打开 Engine 数据目录，路径由 Engine 快照提供 |
| `doc` | UI | 本地静态文本（about/manual/changelog 等） |
| `testNotify` | UI | 本地调用通知 helper（Engine 无关） |
| `quit` | UI | 本地关闭流程：通知 Engine 安全停止（按 D5），等待退出后退出 UI |

- 移动端/设备协议 `dx-protocol` 不变；`dx-engine-protocol` 只描述 UI↔Engine。
- 阶段 2 定稿时把 §7 中的请求/响应/事件名从点号示例细化为扁平 `snake_case`（如 `settings_get`、`task_update`）；wire 名称、字段与错误码以 [ENGINE_PROTOCOL.md](ENGINE_PROTOCOL.md) 为准。
- 阶段 3 已落地传输层 `rust/dx-ipc`（Named Pipes、分帧、pending、事件队列、超时/取消、对端校验、重连）；实现细节与安全边界见 [STAGE23_IPC.md](STAGE23_IPC.md)。

## 8. 数据流

```text
采集/编码（Engine 子进程 DroidCapture.exe 或 FFmpeg） --stdout 管道--> dx-session（Engine）
      --adb reverse TCP--> 手机 MediaCodec 解码显示            （视频帧不过 IPC、不过 UI）
手机触摸 --> adb reverse --> dx-input（Engine）--> Windows 输入注入（SendInput 等）
UI <== dx-ipc（请求/响应/事件：状态、指标约 10 Hz、任务、日志） ==> Engine
```

- 阶段 6 默认结论（D7）：不引入共享内存/D3D 共享/预览通道；阶段 6 只提交评估报告与 IPC 指标数据。

## 9. 生命周期概要（细节与测试在阶段 7）

```text
UI 启动 → 单实例检查/激活 → 提权（release 一次 UAC）→ Engine 发现/启动（同令牌）
   → Engine：加载配置/日志 → Engine mutex → 服务初始化 → IPC server Ready
   → UI 连接（退避重试）→ hello（协议版本+能力）→ snapshot(rev) → 订阅事件 → 正常 UI
Engine 崩溃：管道断开 + 进程退出被 UI 检测 → 拒绝新请求、UI 显示断开/重启中 → 自动重启（有界退避）→ 重连+快照
UI 退出：无会话 → Engine 立即安全停止；有会话 → 宽限 30 s（D5）等待重连，超时安全停止（停会话→释放虚拟屏→adb reverse 清理→删除标记）
UI 重启：发现已有 Engine（mutex/管道）→ 直接连接接管并拉快照
注销/关机：UI 处理 WM_QUERYENDSESSION/WM_ENDSESSION → 通知 Engine 在预算内停止；Engine 同时监听管道断开/会话结束
```

- 不使用 Job Object `KILL_ON_JOB_CLOSE`；Engine 不会被 UI 强制终止。
- Engine 关闭期间拒绝新任务；运行中任务按取消/等待/安全终止策略处理；任务表与事件队列有上限。

## 10. 代码布局预览（阶段 2–5 落地）

```text
rust/
  dx-engine-protocol/src/{lib.rs, envelope.rs, requests.rs, responses.rs, events.rs, errors.rs, dto.rs, version.rs, capabilities.rs}
  dx-ipc/src/{lib.rs, framing.rs, transport.rs, server.rs, client.rs, pending.rs, events.rs, connection.rs, limits.rs}
  dx-engine/src/{lib.rs, main.rs, services/{mod.rs, device.rs, display.rs, projection.rs, settings.rs, update.rs, status.rs}, ipc/{mod.rs, handlers.rs, tasks.rs}, cli/{mod.rs, device.rs, display.rs, input.rs, media.rs, proto.rs, session.rs, startup.rs, fix_display.rs}}
  dx-app/src/{lib.rs, main.rs, cli.rs（gui/notify/转发）, cli/{gui.rs, notify.rs, tools.rs…}, win.rs}
  dx-shell/src/{… 现有文件, bridge.rs 适配 IPC 客户端 …}
```

## 11. 风险与实现约定

1. **`gui.rs` 抽取是最大工作量**：按 §4 审计清单（`apply_display`、`build_session`、`spawn_session_monitor`、`stop_blocking`、`task_*`、`shutdown`、announce 方法等）分批迁入 Service；先做进程内服务化（行为不变、测试全绿、单独提交），再切 IPC（D10）。
2. **CLI 搬迁风险**：6 个 CLI 模块与 3 个测试文件迁往 `dx-engine`；`tests` 目录中的 `stage7_cli.rs` 已改为 `BIN`/in-process 混合需拆分。转发逻辑与迁移分提交，可回退。
3. **Engine 可执行文件名**：Cargo 目标名（crate 名）不能用点号，bin 目标用 `dx-engine`，`xtask build engine` 复制为 `dist/DroidExtend.Engine.exe`；安装器安装为 `DroidExtend.Engine.exe`；UI 定位顺序 `DX_ENGINE_EXE` → 同目录 `DroidExtend.Engine.exe` → 同目录 `dx-engine.exe`。
4. **更新/安装双进程**（D6）：`tools/installer/DroidExtend.iss` 的 `CloseApplications`/`AppMutex` 需覆盖两个进程；安装器运行前 Engine 先停会话并退出，安装器关闭残留 UI/Engine；更新失败保留旧 exe。
5. **e2e 回归基线**：审计时仓库中未找到“e2e 163 项”自动化套件（`tests/` 仅有夹具；`docs/evidence/` 为历史证据）。回归以 `cargo test --offline --workspace`（39 suites / 1508 passed）、`cargo xtask check`、`tools/bench/bench.ps1`、手工三场景与公告/更新/驱动手工清单为准；阶段 5 报告如实记录这一点，不虚构 163 项结果。
6. **权限模型（D2 B）安全收益有限**：两进程均为管理员；管道 ACL 当前用户 + PID/SID 校验必须实现并测试；管道名带用户 SID 防跨用户。
7. **无异步运行时**：`dx-ipc` 用 std 线程 + channel/mutex/Condvar（读线程、写线程、事件分发），禁止无界队列与 UI 线程阻塞等待。
8. **管理器/测试隔离**：`DX_INSTANCE_SUFFIX` 继续用于并行实例；基准脚本的 `--no-elevate` 启动路径在拆分后仍可用（Engine 由同一 UI 启动，继承非提权令牌）。

## 12. 分阶段迁移计划（提交点与回退）

| 阶段 | 交付 | 提交点（预期文案） | 回退 |
| --- | --- | --- | --- |
| 0 ✅ | 审计、ADR、基准脚本与数据 | `docs(stage20): …`（ddffe22） | 文档/数据独立，可单独回退 |
| 1 | 本文档（中英） | `docs(stage21): 目标架构与边界定义` | 文档独立 |
| 2 | `rust/dx-engine-protocol` + 测试 | `feat(protocol): dx-engine-protocol` | 删除新 crate，无引用 |
| 3 | `rust/dx-ipc` + 真实管道测试 | `feat(ipc): dx-ipc 传输层` | 删除新 crate，无引用 |
| 4 | (a) `gui.rs` 编排抽成进程内 Service（行为不变、测试全绿）(b) 新建 `dx-engine`（Service+IPC server+bin、CLI 迁移）(c) UI 切 IPC 客户端并删直接业务调用 | 三个独立提交 | (c) 回退到 (b) 时 UI 仍可走进程内 Service（如需）；(b) 回退恢复到 (a) |
| 5 | Bridge 适配、事件适配、连接状态 UI、重连快照、回归 | `feat(ui): Bridge 走 IPC` | 回退该提交即恢复进程内服务 |
| 6 | 视频/高频通道结论报告（中英）+ 10 Hz 指标 IPC 性能数据 | `docs(stage26): 视频与高频通道结论` | 文档独立 |
| 7 | 生命周期状态机、崩溃恢复、杀 UI/杀 Engine/双 UI/UI 重启接管测试 | `feat(lifecycle): …` | 按提交回退 |
| 8 | xtask `build ui|engine|all`、双 exe 版本字面量、`set-version`/`verify-version`、安装器双进程、更新/回滚流程 | `feat(build): 双进程构建与发布` | 按提交回退；安装器可回退到只关 UI 的旧脚本 |
| 9 | 用 `tools/bench/bench.ps1` 复测 + 对比报告（中英） | `docs(stage29): 资源与性能复测` | 文档/数据独立 |
| 10 | 最终验收报告（中英）与交付 | `docs(stage210): 最终验收与交付报告` | 文档独立 |

每阶段完成：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --offline --workspace`、`cargo xtask check`（阶段 4 起另加 `cargo tree` 依赖规则检查），推送 `main` 与 `rust-rewrite`。
