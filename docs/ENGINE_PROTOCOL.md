# 阶段 2：公共协议 dx-engine-protocol

> 依据：《DroidExtend 双进程拆分与接口设计阶段任务（修订版 v2）》§4；架构基线 [STAGE21_ARCHITECTURE.md](STAGE21_ARCHITECTURE.md)（ADR D1–D10 冻结）。英文版：[ENGINE_PROTOCOL.en.md](ENGINE_PROTOCOL.en.md)。

## 1. 范围与边界

- 新 crate `rust/dx-engine-protocol`，只描述 **UI ↔ Engine** 的消息：信封、请求、响应、事件、DTO、错误、版本与能力协商。
- 不依赖任何业务 crate（dx-core/dx-device/dx-display/dx-media/dx-input/dx-session/dx-update/dx-protocol）、窗口库或 IPC 实现；只依赖 `serde` 与 `serde_json`。设备线协议 `dx-protocol` 不加入任何 UI↔Engine 消息。
- 强类型 Rust 数据结构 + `serde`/`serde_json` 编解码；业务代码不得手拼 JSON。
- 本阶段只交付协议 crate 与文档；传输层（Named Pipes、framing、pending、事件队列）在阶段 3 的 `dx-ipc` 实现。

## 2. 模块布局

| 文件 | 内容 |
| --- | --- |
| `src/envelope.rs` | `Envelope`、`MessageKind`、`Message`、`RequestId`/`TaskId`、`validate()`、`negotiate()`、`decode()` |
| `src/version.rs` | `ProtocolVersion`、`SupportWindow`、`VersionCompatibility`、`SUPPORT_WINDOW`、`check_peer_version()` |
| `src/capabilities.rs` | `Feature`、`Capabilities`（去重有序集合、交集/并集、未知值降级） |
| `src/error.rs` | `ErrorCode`、`UpgradeGuidance`、`VersionConflict`、`ErrorContext`、`ProtocolError` |
| `src/requests.rs` | `Request`（32 个业务请求 + 7 个阶段 5 UI 兼容桥请求 = 39 个）及参数结构 |
| `src/responses.rs` | `Response`、`ResponseData`（17 种成功载荷：15 个业务载荷 + `ui`/`ui_boot`） |
| `src/events.rs` | `Event`（11 个事件）、`EventDelivery`、`CoalesceKey` |
| `src/dto.rs` | UI 可见的全部 DTO（设备、显示、会话、设置、公告、更新、任务、日志、诊断、问答、快照） |
| `src/lib.rs` | 重导出、`CRATE_NAME`/`RESPONSIBILITY`/`VERSION`、文档示例 |
| `tests/wire.rs` | 跨 JSON 线格式的集成测试（往返、未知字段/枚举、版本矩阵、错误码、信封校验） |

## 3. 信封与线格式

每一帧是一个 JSON 对象（阶段 3 在其外加 `u32 LE` 长度前缀）：

```json
{
  "protocol_version": { "major": 1, "minor": 0 },
  "request_id": 7,
  "kind": "request",
  "task_id": null,
  "seq": null,
  "timestamp": 1798041600000,
  "idempotency_key": "settings-1",
  "payload": { }
}
```

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `protocol_version` | `{major: u16, minor: u16}` | 发送方协议版本；`major` 必须非 0 |
| `request_id` | `u64` | 连接内唯一；请求/响应为非 0；事件固定为 `0` |
| `kind` | `"request" \| "response" \| "event"` | 消息种类 |
| `task_id` | `Option<String>` | 关联任务；1–64 字节；省略时不序列化 |
| `seq` | `Option<u64>` | 仅事件携带，每连接从 1 起单调递增 |
| `timestamp` | `Option<u64>` | 帧产生时间，Unix 毫秒 |
| `idempotency_key` | `Option<String>` | 仅写请求携带；1–128 字节；重试同一键不重复执行 |
| `payload` | JSON 对象 | 由 `kind` 决定的结构：请求 `{method, params}`、响应 `{data|error}`、事件 `{event, ...}` |

`Envelope::validate()` 的结构不变量：

1. `protocol_version.major != 0`。
2. 请求/响应：`request_id != 0` 且 `seq` 必须为 `None`。
3. 事件：`request_id == 0` 且 `seq` 必须为 `Some`；`Envelope::event(seq, …)` 拒绝 `seq == 0`。
4. `task_id` 若存在，长度 1–64 字节。
5. `idempotency_key` 只允许出现在请求上，长度 1–128 字节。

`Envelope::negotiate()` 校验对端版本（见 §4）；`Envelope::decode()` 先 `validate()`，再按 `kind` 把 `payload` 解析为 `Message::Request/Response/Event`，响应还会再校验 `data` 与 `error` 恰有其一。所有校验失败统一返回 `invalid_argument` 错误码。

> 命名说明：阶段 1 §7 用点号示例（如 `settings.get`）描述请求分组；阶段 2 定稿的 wire 名称是扁平的 `snake_case`（如 `settings_get`），请求/响应/事件统一使用下划线命名，具体以本文 §5–§7 为准。

## 4. 版本与能力协商

### 4.1 协议版本

- 协议版本 `MAJOR.MINOR` 独立于应用版本（应用 3.3.2 仍用协议 1.0）。
- 常量：`PROTOCOL_VERSION = 1.0`、`PROTOCOL_MAJOR = 1`、`PROTOCOL_MINOR = 0`、`SUPPORT_WINDOW = SupportWindow{major: 1, min_minor: 0, max_minor: 0}`。`ProtocolVersion::parse()` 只接受十进制数字加一个点（如 `1.0`、`65535.65535`），拒绝空白、符号与多余的点。
- 同 `MAJOR` 且对端 `minor` 在支持区间 `[min_minor, max_minor]` 内视为兼容，协商结果为 `major` 加两端较小的 `minor`。

### 4.2 兼容性矩阵

| 对端版本 | `VersionCompatibility` | 升级指引 `UpgradeGuidance` | 说明 |
| --- | --- | --- | --- |
| `major` 不同 | `MajorMismatch` | `incompatible_builds` | 不兼容构建，需成对更新 |
| `minor > max_minor` | `PeerTooNew` | `upgrade_application` | 对端比本机新，需升级本端应用 |
| `minor < min_minor` | `PeerTooOld` | `upgrade_peer` | 对端过旧，需升级对端 |
| 区间内 | `Compatible{negotiated}` | — | 兼容，结果为协商版本 |

不兼容时 `check_peer_version()` 返回 `version_incompatible` 错误的 `ProtocolError`，其 `context.version` 携带 `{local, peer, guidance}`（`local` 取支持区间上界），`context.operation` 固定为 `hello`（不兼容只会发生在握手阶段）。

### 4.3 握手流程

1. UI 连接后第一条请求必须是 `hello`，`params` 为 `{client, capabilities, protocol_version}`。
2. Engine 用 `check_peer_version(peer)` 校验：不兼容则以 `version_incompatible` 错误响应并断开；兼容则取 `Capabilities::intersection` 作为协商能力集。
3. Engine 回复 `hello`，`data` 为 `{engine, protocol, capabilities, snapshot_rev}`。
4. UI 随后拉取 `snapshot`（带 `rev`），并开始接收事件（每连接 `seq` 单调递增；不连续或快照过期时重新拉快照）。

### 4.4 能力集合

`Feature` 的 wire 名称：`device_management`、`display_management`、`projection`、`input_control`、`settings`、`announcements`、`updates`、`diagnostics`、`logs`、`task_control`、`prompts`，以及 `unknown`。`Capabilities` 是 `BTreeSet<Feature>` 的透明包装：去重、有序、交集与并集都会过滤 `unknown`；反序列化时未知能力名降级为 `Feature::Unknown`，因此新版本对端多出的能力不会被旧版本误判为失败。

## 5. 请求目录（39）

请求 `payload` 形如 `{"method": "<wire 名>", "params": {...}}`（无参数时省略 `params`）。写操作可在信封上带 `idempotency_key`；`Request::is_write()` 标出写操作，`is_handshake()` 标出 `hello`。

| # | `method` | 参数 | 预期成功载荷 | 说明 |
| --- | --- | --- | --- | --- |
| 1 | `hello` | `HelloRequest{client, capabilities, protocol_version}` | `hello` | 握手，必须第一条 |
| 2 | `snapshot` | — | `snapshot` | 拉取全量状态（带 `rev`） |
| 3 | `engine_status` | — | `engine_status` | Engine 状态 |
| 4 | `engine_shutdown` | `{reason: ShutdownReason, grace_ms: u32}` | `done` | 排空任务后退出；期间 `engine_state` 事件 |
| 5 | `cancel` | `{target: CancelTarget}` | `cancel` | 取消在途请求或后台任务 |
| 6 | `settings_get` | — | `settings` | 读取设置文档 |
| 7 | `settings_update` | `{changes: SettingsValues}` | `settings` | 原子应用修改并返回新快照 |
| 8 | `settings_reset` | — | `settings` | 恢复默认 |
| 9 | `device_list` | — | `device_list` | 刷新设备列表 |
| 10 | `device_refresh` | — | `device_list` | 重新发现设备 |
| 11 | `device_diagnose` | `{serial?: Option<String>}` | `task_accepted` | 设备诊断任务 |
| 12 | `device_install_apk` | `{serial?, force: bool}` | `task_accepted` | 安装手机端 APK |
| 13 | `device_install_usb_driver` | — | `task_accepted` | 安装/修复 USB 驱动 |
| 14 | `display_attach` | `{width, height, refresh_hz}` | `display` | 挂载虚拟显示器 |
| 15 | `display_detach` | `{display_id?: Option<String>}` | `display` | 移除虚拟显示器 |
| 16 | `display_vdd_on` | — | `display` | 启用 VDD |
| 17 | `display_vdd_off` | — | `display` | 停用 VDD |
| 18 | `display_install` | — | `task_accepted` | 安装 VDD |
| 19 | `display_uninstall` | — | `task_accepted` | 卸载 VDD |
| 20 | `display_cleanup_orphans` | — | `done` | 清理遗留虚拟屏 |
| 21 | `display_fix` | — | `task_accepted` | 虚拟屏自愈/修复 |
| 22 | `session_start` | `{serial?: Option<String>, restart: bool}` | `session` | 开始投屏（状态经 `session_changed` 推进） |
| 23 | `session_stop` | — | `session` | 停止投屏 |
| 24 | `session_state` | — | `session` | 当前会话状态 |
| 25 | `update_check` | — | `update` | 检查更新 |
| 26 | `update_install` | `{version?: Option<String>}` | `task_accepted` | 下载/校验/安装协调 |
| 27 | `announcements_check` | — | `announcements` | 拉取公告 |
| 28 | `announcements_read` | `{ids: Vec<String>}` | `announcements` | 标记已读（空列表表示全部） |
| 29 | `task_answer` | `{task_id, prompt_id, choice}` | `done` | 回答等待中的任务提问 |
| 30 | `diagnostic_linkspeed` | `{serial?: Option<String>}` | `diagnostic` | 链路速度诊断报告 |
| 31 | `diagnostic_cursor_check` | — | `diagnostic` | 光标检测报告 |
| 32 | `logs_get` | `{limit?: u32, before_ms?: Option<u64>}` | `logs` | 分页读取 Engine 日志 |
| 33 | `ui_snapshot` | — | `ui` | 兼容桥 `snapshot`：旧桥快照载荷，`engine` 节带连接状态 |
| 34 | `ui_logs` | `{since: u64}` | `ui` | 兼容桥 `logs`：从 `since` 起的日志页 |
| 35 | `ui_act` | `{name: String, payload: Value}` | `ui` | 兼容桥 `act`：动作名与载荷原样交给 Engine 内 `GuiBackend` |
| 36 | `ui_event` | `{event: String, payload: Value}` | `done` | 窗口通知：`hidden_to_tray`、`shown`、`theme_changed{data.dark}`、`max_changed{data.maximized}` |
| 37 | `ui_geometry` | `{geometry: {x, y, width, height, maximized}}` | `done` | 保存窗口几何（`UiGeometry`） |
| 38 | `ui_boot` | — | `ui_boot` | 首屏引导数据（外观、关闭动作、几何、语言、版本、PID） |
| 39 | `ui_shutdown` | `{reason: "quit" \| "power_off"}` | `done` | 兼容桥退出请求：Engine 执行关闭流程 |

说明：

- 预期成功载荷是阶段 4 实现与阶段 5 Bridge 映射的约定；耗时操作返回 `task_accepted`（`{task_id}`），进度与终态通过 `task_update` 事件推进，失败时 `TaskState.error` 携带结构化错误。
- 取消：`CancelTarget` 为 `{"kind":"request","id":<request_id>}` 或 `{"kind":"task","id":"<task_id>"}`；`CancelAck.outcome` 取值 `cancelled`、`not_found`、`already_completed`、`too_late_runs_to_completion`、`unknown`。
- `ShutdownReason`：`client_exit`、`user_quit`、`update`、`session_end`、`system_end`、`unknown`。
- 33–39 为阶段 5 引入的 UI 兼容桥请求：`dx-shell` 经 IPC 让 Engine 执行原 `gui.rs` 的桥动作，使前端命令名与返回结构保持不变；它们不属于业务域接口，业务集成使用 1–32。

## 6. 响应目录（17 种成功载荷 + 错误）

响应 `payload` 为 `{"data": {...}}` 或 `{"error": {...}}`，`data` 与 `error` 恰有其一（`Response::validate()` 强制）。成功载荷用 `"type"` 区分：

| `type` | DTO | 说明 |
| --- | --- | --- |
| `hello` | `HelloAck` | 握手结果 |
| `snapshot` | `Snapshot` | 全量状态快照（带 `rev`） |
| `engine_status` | `EngineStatus` | Engine 状态 |
| `done` | — | 无载荷成功（重置设置、停止会话等） |
| `task_accepted` | `TaskAccepted{task_id}` | 长任务已受理 |
| `cancel` | `CancelAck{outcome}` | 取消结果 |
| `settings` | `SettingsSnapshot{revision, values}` | 设置文档 |
| `device_list` | `DeviceList` | 设备列表 |
| `display` | `DisplayState` | 虚拟显示状态 |
| `session` | `SessionState` | 会话状态 |
| `update` | `UpdateState` | 更新状态 |
| `announcements` | `AnnouncementsState` | 公告状态 |
| `task` | `TaskState` | 任务状态 |
| `logs` | `LogsPage` | 日志页 |
| `diagnostic` | `DiagnosticReport` | 诊断报告 |
| `ui` | `UiReply{value}` | 兼容桥载荷（`ui_snapshot`/`ui_logs`/`ui_act` 的返回值，原样交给前端） |
| `ui_boot` | `UiBootReply{dark, close_action, geometry, lang, version, pid, started_at_ms}` | 首屏引导数据 |

## 7. 事件目录（11）

事件 `payload` 形如 `{"event": "<wire 名>", ...}`；信封 `request_id = 0`、`seq` 非零且每连接严格递增。

| `event` | 载荷 | 投递策略 | 说明 |
| --- | --- | --- | --- |
| `engine_state` | `{lifecycle, snapshot_rev, active_tasks}` | `must_deliver` | Engine 生命周期变化 |
| `task_update` | `{task: TaskState}` | 终态 `must_deliver`；非终态 `coalesce(task_progress)` | 任务推进/终态 |
| `device_changed` | `DeviceList` | `must_deliver` | 设备列表变化 |
| `display_changed` | `DisplayState` | `must_deliver` | 虚拟显示状态变化 |
| `session_changed` | `SessionState` | `must_deliver` | 会话状态变化（不含指标） |
| `metrics` | `{session: SessionStats, snapshot_rev, timestamp_ms}` | `coalesce(metrics)` | 约 10 Hz 实时指标，只保留最新值 |
| `update_changed` | `UpdateState` | `must_deliver` | 更新流程状态变化 |
| `announcements_changed` | `AnnouncementsState` | `must_deliver` | 公告状态变化 |
| `logs` | `LogBatch{entries, dropped}` | `coalesce(logs)` | 日志行，有界合并并报告丢弃数 |
| `ask_changed` | `AskState` | `must_deliver` | 待回答提问变化 |
| `ui` | `UiEvent{kind, data}` | `must_deliver` | UI 通知：`theme_changed{data.dark}`、`quit`、`hidden_to_tray`、`shown`、`max_changed{data.maximized}` |

`EventDelivery`：`must_deliver`（不得丢弃，队列满时背压）、`coalesce(key)`（同键合并，保留最新值）、`droppable`（允许丢弃）。掉线期间的状态变化不靠事件补发：重连后由带 `rev` 的快照恢复。

## 8. DTO 目录

所有 DTO 未知字段忽略；新增可选字段带 `#[serde(default)]`（或 `default + skip_serializing_if`）；枚举带 `#[serde(rename_all = "snake_case")]` 与 `#[serde(other)] Unknown` 降级。DTO 不包含内部句柄、指针或 UI 文案。

| DTO | 字段 |
| --- | --- |
| `EngineInfo` | `version, pid, started_at_ms` |
| `EngineLifecycle` | `starting, ready, draining, stopping, stopped, unknown` |
| `EngineStatus` | `lifecycle, info, snapshot_rev, capabilities, active_tasks, session_running` |
| `ClientInfo` | `name, version, pid` |
| `HelloAck` | `engine, protocol, capabilities, snapshot_rev` |
| `DeviceState` | `connected, offline, unauthorized, connecting, unknown` |
| `DeviceSummary` | `serial, state, model?, android_version?, screen_width?, screen_height?, selected` |
| `DeviceList` | `devices, updated_at_ms` |
| `DisplayMode` | `width, height, refresh_hz, label` |
| `DisplayState` | `attached, display_id?, mode?, vdd_installed?, available_modes, updated_at_ms` |
| `SessionPhase` | `idle, starting, streaming, stopping, error, unknown` |
| `SessionStats` | `fps, target_fps, latency_ms?, bitrate_kbps, frames_sent, dropped_frames, last_frame_at_ms?` |
| `SessionState` | `phase, running, device_serial?, mode?, encoder?, stats, error?, updated_at_ms` |
| `SettingsValues` | `serde_json::Map<String, Value>`（设置键为字符串，值与 `settings.json` 一致） |
| `SettingsSnapshot` | `revision, values` |
| `AnnouncementLevel` | `info, important, warning, unknown` |
| `AnnouncementItem` | `id, level, title, title_en?, body, body_en?, link?, link_text?, link_text_en?, published_at, pinned, read` |
| `AnnouncementsState` | `enabled, items, unseen, last_check_ms?, last_error?, fetched_at_ms?` |
| `UpdatePhase` | `idle, checking, up_to_date, available, downloading, ready_to_install, installing, error, unknown` |
| `UpdateProgress` | `downloaded, total?` |
| `UpdateState` | `phase, current_version, latest_version?, notes?, release_url?, progress?, error?, checked_at_ms?` |
| `TaskPhase` | `queued, running, waiting_for_input, succeeded, failed, cancelled, timed_out, unknown` |
| `TaskProgress` | `current, total?, message?` |
| `TaskState` | `task_id, kind, phase, progress?, error?, started_at_ms, updated_at_ms` |
| `TaskAccepted` | `task_id` |
| `CancelTarget` | `{"kind":"request","id":u64}` 或 `{"kind":"task","id":String}` |
| `CancelOutcome` | `cancelled, not_found, already_completed, too_late_runs_to_completion, unknown` |
| `CancelAck` | `outcome` |
| `LogLevel` | `debug, info, warn, error, unknown` |
| `LogSource` | `engine, ui, unknown` |
| `LogEntry` | `timestamp_ms, level, source, text` |
| `LogBatch` | `entries, dropped` |
| `LogsPage` | `entries, next_before_ms?` |
| `DiagnosticStatus` | `pass, warn, fail, skipped, unknown` |
| `DiagnosticEntry` | `name, status, summary, detail?` |
| `DiagnosticReport` | `kind, entries, generated_at_ms` |
| `AskOption` | `value, label, primary, destructive` |
| `AskPrompt` | `prompt_id, kind, title, body, options, default_choice?` |
| `AskState` | `prompts` |
| `Snapshot` | `rev, engine, settings, devices, display, session, update, announcements, ask` |
| `UiLogsRequest` | `since` |
| `UiActRequest` | `name, payload` |
| `UiEventRequest` | `event, payload` |
| `UiGeometry` | `x, y, width, height, maximized` |
| `UiGeometryRequest` | `geometry` |
| `UiShutdownReason` | `quit, power_off` |
| `UiShutdownRequest` | `reason` |
| `UiReply` | `value` |
| `UiBootReply` | `dark, close_action, geometry, lang, version, pid, started_at_ms` |
| `UiEvent` | `kind, data` |

`?` 表示 `Option`。`Snapshot.rev` 是 Engine 状态版本号：每次状态变化递增，事件里的 `snapshot_rev` 与之一致；UI 发现序号缺口或 `rev` 不连续时重新拉取快照。

## 9. 错误码与错误对象

`ProtocolError{code, message, context?}`：`code` 是稳定枚举，UI 只按 `code` 分支；`message` 仅用于日志与测试，不作为面向用户的文案；`context` 是可选的结构化诊断（`operation?`、`field?`、`task_id?`、`retryable`、`retry_after_ms?`、`version?`），不包含敏感路径、凭据或系统信息。`ErrorCode::is_retryable()` 为 `true` 的码：`busy`、`resource`、`ipc`、`timeout`；`ProtocolError::is_retryable()` 在 `context.retryable == true` 时也为 `true`。

| `code` | 含义 | 典型场景 |
| --- | --- | --- |
| `invalid_argument` | 参数或帧结构不合法 | 信封校验失败、未知 `method`、字段类型错误 |
| `not_found` | 目标不存在 | 任务/设备/公告 id 不存在 |
| `busy` | 资源正被占用 | 已有会话运行、单实例冲突 |
| `permission` | 权限不足 | 驱动安装/系统操作被拒 |
| `resource` | 资源不足或不可用 | 无可用采集源、端口耗尽 |
| `ipc` | 连接/管道错误 | 断线、写失败、帧超限 |
| `internal` | Engine 内部错误 | 未预期的失败 |
| `version_incompatible` | 协议版本不兼容 | 握手版本不在支持区间 |
| `cancelled` | 请求或任务被取消 | `cancel` 生效 |
| `timeout` | 请求或任务超时 | 等待设备/命令超时 |
| `unknown` | 未知值 | 新版本对端的错误码降级 |

## 10. 协议示例

握手请求：

```json
{
  "protocol_version": { "major": 1, "minor": 0 },
  "request_id": 1,
  "kind": "request",
  "payload": {
    "method": "hello",
    "params": {
      "client": { "name": "DroidExtend.UI", "version": "3.3.2", "pid": 1234 },
      "capabilities": ["device_management", "projection", "settings", "announcements", "updates"],
      "protocol_version": { "major": 1, "minor": 0 }
    }
  }
}
```

握手响应：

```json
{
  "protocol_version": { "major": 1, "minor": 0 },
  "request_id": 1,
  "kind": "response",
  "payload": {
    "data": {
      "type": "hello",
      "engine": { "version": "3.3.2", "pid": 5678, "started_at_ms": 1798041600000 },
      "protocol": { "major": 1, "minor": 0 },
      "capabilities": ["device_management", "projection", "settings", "announcements", "updates"],
      "snapshot_rev": 12
    }
  }
}
```

不兼容响应（`payload` 为 `{"error": {...}}`）：

```json
{
  "protocol_version": { "major": 1, "minor": 0 },
  "request_id": 1,
  "kind": "response",
  "payload": {
    "error": {
      "code": "version_incompatible",
      "message": "protocol version 2.0 is incompatible with 1.0 (install matching UI and Engine builds)",
      "context": {
        "operation": "hello",
        "retryable": false,
        "version": {
          "local": { "major": 1, "minor": 0 },
          "peer": { "major": 2, "minor": 0 },
          "guidance": "incompatible_builds"
        }
      }
    }
  }
}
```

写请求 + 幂等键：

```json
{
  "protocol_version": { "major": 1, "minor": 0 },
  "request_id": 2,
  "kind": "request",
  "task_id": null,
  "seq": null,
  "timestamp": null,
  "idempotency_key": "settings-7",
  "payload": { "method": "settings_update", "params": { "changes": { "fps": 60 } } }
}
```

事件：

```json
{
  "protocol_version": { "major": 1, "minor": 0 },
  "request_id": 0,
  "kind": "event",
  "seq": 42,
  "payload": {
    "event": "metrics",
    "session": {
      "fps": 58.2, "target_fps": 60, "latency_ms": 5.1, "bitrate_kbps": 8120,
      "frames_sent": 1200, "dropped_frames": 3, "last_frame_at_ms": 1798041600123
    },
    "snapshot_rev": 12,
    "timestamp_ms": 1798041600123
  }
}
```

## 11. 测试与验收

- 单元测试 46 个：版本解析/比较窗口与协商矩阵、能力去重/交集/并集与未知能力降级、错误码与重试性、升级指引、信封校验与编解码、请求/响应/事件命名与策略、DTO 往返与向后兼容（缺省字段、未知字段、未知枚举）。
- 线格式集成测试 `tests/wire.rs` 10 个：全部请求/响应/事件跨 JSON 往返、`event_delivery_policies_are_stable`、`unknown_fields_are_ignored_end_to_end`、`unknown_enum_values_degrade_to_unknown_end_to_end`、`version_negotiation_matrix`、`incompatible_handshake_yields_structured_error_with_guidance`、`error_codes_cover_the_documented_set`、`envelope_validation_errors_use_invalid_argument` 等。
- 文档测试 1 个（`lib.rs` 示例）。
- 结果：`cargo test --offline -p dx-engine-protocol` → 46 + 10 + 1 通过，0 失败；`cargo clippy --offline -p dx-engine-protocol --all-targets -- -D warnings` 通过；`cargo fmt --check` 通过；`cargo xtask verify-version` 通过（3.3.2，versionCode 86，25 处版本字面量）。
- `dx-engine-protocol/Cargo.toml` 依赖仅 `serde`、`serde_json`；crate 内无 `dx-protocol` 引用。

## 12. 与阶段 1 §7 的差异记录

1. 请求/响应/事件的 wire 名称定位为扁平 `snake_case`（`settings_get`、`task_update`…），不是点号分层名。
2. 新增的可选字段：`Snapshot` 明确包含 `rev, engine, settings, devices, display, session, update, announcements, ask`；`DeviceSummary` 增加屏幕尺寸；`DisplayState` 增加 `available_modes`；`SessionState` 增加 `stats`（`SessionStats`）。
3. 公告 DTO 以已有 `AnnouncementsState`/`AnnouncementItem` 字段为准（含 `enabled/unseen/last_error/fetched_at_ms`、`pinned/read/title_en/body_en/link_text_en`），阶段 4 的 UpdateService 直接转换。
4. 错误码新增 `unknown`（未知码降级）；`event` 中任务事件统一为 `task_update`（终态 `must_deliver`，非终态按 `task_progress` 合并）；日志事件名为 `logs`，更新事件名为 `update_changed`，公告事件名为 `announcements_changed`。
5. `engine_shutdown` 为普通请求返回 `done`，生命周期推进由 `engine_state` 事件与 `EngineState` 体现；没有额外 `shutdown_ack` 载荷。
6. 阶段 5 新增 7 个 `ui_*` 兼容桥请求（`ui_snapshot`/`ui_logs`/`ui_act`/`ui_event`/`ui_geometry`/`ui_boot`/`ui_shutdown`）、2 个响应载荷（`ui`/`ui_boot`）与 1 个事件（`ui`）；`ui` 请求/响应/事件的载荷是旧 JS 桥的 JSON，不经业务域 DTO 强类型建模。
7. 阶段 7：`UiBootReply` 增加带默认值的 `started_at_ms`（Engine 进程启动时间，Unix 毫秒）；协议版本仍为 1.0，旧对端缺省为 0。
