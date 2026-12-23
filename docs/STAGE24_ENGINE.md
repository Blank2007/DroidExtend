# 阶段 4：Engine 进程入口与服务层 dx-engine

> 依据：《DroidExtend 双进程拆分与接口设计阶段任务（修订版 v2）》§6；协议基线 [ENGINE_PROTOCOL.md](ENGINE_PROTOCOL.md)；传输层 [STAGE23_IPC.md](STAGE23_IPC.md)。英文版：[STAGE24_ENGINE.en.md](STAGE24_ENGINE.en.md)。

## 1. 范围与边界

- 新 crate `rust/dx-engine`：Engine 可执行入口（`dx-engine.exe`）、Application Service 层、IPC Server 与服务层集成、Ready/Shutdown 状态、单元与集成测试。
- 依赖：`dx-core`、`dx-device`、`dx-display`、`dx-session`、`dx-update`、`dx-engine-protocol`、`dx-ipc`、`serde_json`；**不依赖** `dx-shell`、`wry`、`tao`、WebView 或任何窗口/托盘组件（`cargo tree -p dx-engine` 可核对）。
- 现状（阶段 4 完成点）：Engine 侧 32 个协议请求全部有处理器；业务 crate 已具备服务接口的流程返回真实数据/任务，仍由 UI 进程 `gui.rs` 编排的流程（会话起停、APK/USB 驱动安装、显示修复、两项诊断）返回结构化 `resource` 错误 `not_migrated(op)`，不伪造结果；UI 改为经 IPC 调用属于阶段 5。
- 二进制在 workspace 内名为 `dx-engine.exe`（`[[bin]] name = "dx-engine"`）；按任务书「产物 `DroidExtend.Engine.exe`」在阶段 5 的打包与 UI 拉起 Engine 时改名/复制，阶段 4 不改安装包内容。

## 2. 模块布局

| 文件 | 内容 |
| --- | --- |
| `src/lib.rs` | crate 文档、`VERSION`、模块声明与重导出 |
| `src/engine.rs` | `Engine`：组合 Core 与各 Service；`new(PathResolver)`、`snapshot()`、`handle(&Request)`、`mark_ready()`；`engine_shutdown` 的 Draining 编排 |
| `src/server.rs` | `EngineServerConfig`、`EngineServer`：绑定并 accept、每连接请求循环、hello 编排、事件推送线程（seq 递增） |
| `src/main.rs` | `dx-engine` 入口：参数解析、日志、单实例、初始化、启动失败诊断、退出 |
| `src/instance.rs` | `InstanceGuard`：每用户单实例 mutex（`Local\DroidExtend.Engine.<后缀>`，`DX_INSTANCE_SUFFIX` 可隔离测试） |
| `src/services/mod.rs` | `Core`（共享路径/事件/日志/任务/生命周期/rev）、`not_migrated(op)` |
| `src/services/settings.rs` | `SettingsService`：dx-core 设置，包装为快照、修改、重置 |
| `src/services/devices.rs` | `DeviceService`：设备列表缓存、刷新、诊断任务、APK/USB 驱动安装入口 |
| `src/services/display.rs` | `DisplayService`：虚拟屏状态、attach/detach、VDD 启停、安装/卸载任务、残留清理 |
| `src/services/projection.rs` | `ProjectionService`：会话状态与起停（当前为未迁移占位） |
| `src/services/update.rs` | `UpdateService`：检查更新、安装任务（dx-update） |
| `src/services/announcements.rs` | `AnnouncementService`：检查与已读（dx-update `announce`） |
| `src/events.rs` | `EventHub`/`Subscription`：引擎内部事件广播，`next_event(timeout, cancel)` |
| `src/tasks.rs` | `TaskTable`/`TaskHandle`：有界任务表、取消、提问应答（`offer_answer`）、`drain`/`cancel_all` |
| `src/logs.rs` | `LogStore`：4000 行环形日志，`LogsGet` 分页 |
| `src/limits.rs` | Engine 侧限制常量与校验 |
| `src/tests.rs` | 15 个单元测试（Engine 级，无管道） |
| `tests/pipe.rs` | 8 个真实命名管道集成测试（含 `dx-engine` 二进制端到端） |

## 3. 启动顺序与生命周期

`main.rs` 的顺序与任务书一致：

1. 解析参数（`--pipe <name>` / `--pipe=<name>`、`--data-dir <path>` / `--data-dir=<path>`、`-V/--version`、`-h/--help`；未知参数或缺值 → 用法错误 exit 2）。
2. 打开日志：`Logger::open(log_path, "engine pid=<pid>", …)`，日志行始终带进程名与 PID。
3. 单实例：`InstanceGuard::acquire()`；已有实例时记录日志并 exit 0（后启动者让位，不抢占管道）。
4. 构建 `Engine`（各服务初始化；注册 panic hook 把 panic 写入 engine 日志）。
5. 绑定 `EngineServer`（`--pipe` 覆盖管道名）；绑定失败写日志与 `engine-startup-error.txt` 旁路文件后 exit 1，不静默失败。
6. 记录 `listening on <pipe>` → `Engine::mark_ready()`（置 `Ready`、发首个 `engine_state` 事件、写 `engine ready (version …, pid …)`）→ `server.run()` 阻塞。
7. 收到 `EngineShutdown` 后置 `Draining`，后台线程等待在途任务（`grace_ms`，0 → 默认 3 s，上限 30 s）→ 超时 `cancel_all()` 并再等 2 s → `Stopping` → `Stopped` → `core.request_shutdown()`；`run()` 在 5 s 内退出则进程 exit 0。

生命周期：`Starting → Ready → Draining → Stopping → Stopped`，每次迁移都发布 `engine_state` 事件并写日志。

## 4. 服务层

| 服务 | 封装 | 处理的请求 |
| --- | --- | --- |
| `SettingsService` | dx-core `settings` | `settings_get` / `settings_update` / `settings_reset`（未知键拒绝且不写盘；`engine_shutdown` 等不触碰 `settings.json`） |
| `DeviceService` | `dx_device` + adb | `device_list`（缓存）、`device_refresh`（真实 adb）、`device_diagnose`（任务）、`device_install_apk`/`device_install_usb_driver`（未迁移） |
| `DisplayService` | `dx_display` + VDD | `display_attach`/`detach`（读当前设置）、`display_vdd_on`/`display_vdd_off`、`display_install`/`display_uninstall`（任务）、`display_cleanup_orphans`、`display_fix`（未迁移） |
| `ProjectionService` | `dx_session`/`dx_media`/`dx_input` 的会话状态 | `session_state`（真实状态）；`session_start`/`session_stop`（未迁移） |
| `UpdateService` | `dx_update` | `update_check`（真实检查）、`update_install`（任务） |
| `AnnouncementService` | `dx_update::announce` | `announcements_check`、`announcements_read`（已读状态经设置项/状态文件持久化） |
| `EngineStatusService` | `Core`（并入） | `engine_status`、`snapshot`、`hello`、`logs_get`、`cancel`、`task_answer` |

统一约定：请求处理器同步返回 `Result<ResponseData, ProtocolError>`；参数/状态错误映射为协议错误码；长任务经 `TaskTable::spawn` 返回 `TaskAccepted { task_id }`，完成后发布 `task_update`。

## 5. 请求映射（32 个）

- 真实实现（25）：`hello`、`snapshot`、`engine_status`、`engine_shutdown`、`cancel`、`settings_get`、`settings_update`、`settings_reset`、`device_list`、`device_refresh`、`device_diagnose`、`display_attach`、`display_detach`、`display_vdd_on`、`display_vdd_off`、`display_install`、`display_uninstall`、`display_cleanup_orphans`、`update_check`、`update_install`、`session_state`、`announcements_check`、`announcements_read`、`logs_get`、`task_answer`。
- 未迁移（7，返回 `ErrorCode::Resource`，message = `not_migrated(<op>)`）：`device_install_apk`、`device_install_usb_driver`、`display_fix`、`session_start`、`session_stop`、`diagnostic_linkspeed`、`diagnostic_cursor_check`。阶段 5 把 `gui.rs` 中这些流程搬入服务层后逐项替换。
- `hello`：`check_peer_version` 校验主版本兼容与窗口，协商结果取双方交集能力；`EngineShutdown` 重复调用幂等返回 `Done`。

## 6. IPC Server 规则

- 每条连接一个请求线程 + 一个事件写线程；事件来自 `EventHub` 订阅，`Envelope::event(seq, &event)` 的 `seq` 从 1 递增。
- 握手机制：第一条请求必须是 `hello`，否则回 `invalid_argument` 并断开；同连接重复 `hello` 同样拒绝并断开；版本不兼容时回 `version_incompatible` 响应后断开（由客户端重连/升级）。
- 生命周期门控：`Draining`/`Stopping`/`Stopped` 期间的新请求（`engine_shutdown` 除外）回 `busy`；`engine_shutdown` 回包后关闭该连接。
- 服务端线程 `run()` 每 100 ms 轮询 `accept`，退出时回收连接线程；连接线程在 `Engine` 关闭或 `server.shutdown()` 后 ≤100 ms 内退出。

## 7. 任务、事件与日志

- `TaskTable` 有界；`TaskHandle` 支持 `cancel()`（`CancelOutcome`）与 `offer_answer(choice)`（`task_answer`）；`task_update` 事件携带任务状态变化。
- `LogStore` 为 4000 行环，写日志同时发布 `logs` 事件（客户端批量/合并读取）；日志同时落盘到数据目录的 `DroidExtend.log`。
- 状态快照带 `rev`（仅真实变更递增）；`snapshot` 一次返回 settings/devices/display/session/update/announcements/ask/engine 各节。

## 8. 测试

- 单元测试（`src/tests.rs`，15）：生命周期 Starting/Ready 与事件、hello 协商与不兼容版本、snapshot 各节、settings 读/改/重置、未知键拒绝且不落盘、设备列表初始为空、`session_start` 返回未迁移错误、`logs_get`、取消未知任务、shutdown 幂等并最终 Stopped；`instance.rs` 2 个单测（重名实例与 mutex 名）。
- `main.rs` 单元测试（6）：参数解析（help/version/两种 `--pipe` 形式/`--data-dir`/未知参数与缺值）、日志前缀、默认覆盖、数据目录覆盖。
- 真实命名管道集成测试（`tests/pipe.rs`，8）：
  1. `handshake_snapshot_and_settings_roundtrip_over_pipe` — hello → snapshot → settings 修改持久化 → engine_status；
  2. `events_are_pushed_to_a_connected_client_with_monotonic_seq` — 事件推送、seq 单调递增、收到 `engine_state(Ready)`；
  3. `first_request_must_be_hello` — 非 hello 首请求被拒并断开；
  4. `duplicate_hello_is_rejected` — 重复 hello 被拒并断开；
  5. `incompatible_protocol_major_is_rejected_and_disconnects` — 版本不兼容错误码与断开；
  6. `draining_engine_rejects_new_requests_with_busy` — Draining 期间新请求回 `busy`；
  7. `call_after_client_close_fails_with_disconnected_error` — 关闭后的调用返回 `Disconnected`；
  8. `engine_binary_starts_handshakes_and_exits_on_shutdown` — 真实 `dx-engine.exe` 子进程：`--pipe`/`--data-dir` 启动 → 握手（pid 与子进程一致）→ `logs_get` 含 `engine ready` → `engine_shutdown` 后退出码 0 → 数据目录日志含 `engine pid=` 与 `engine ready`。
- 验收结果：`cargo test -p dx-engine` 全绿（15 + 6 + 8 + 1 doctest，0 failed）；`cargo clippy -p dx-engine --all-targets --offline -- -D warnings` 通过；`cargo fmt --all -- --check` 通过；`cargo test --offline --workspace` 全绿；`cargo run -p xtask -- verify-version` → `PASS (3.3.2, versionCode 86, 27 literals checked)`（新增成员使字面量 26→27，fixture 断言同步）。
- 测试环境说明：Engine 初始化会读取宿主真实显示状态（不参与断言）；管道测试全部使用唯一名字 `\\.\pipe\DroidExtend.EngineTest.<pid>.<tag>.<serial>` 与临时数据目录，`DX_INSTANCE_SUFFIX` 隔离单实例 mutex，测试后清理。

## 9. 偏差与遗留

- 二进制名：workspace 内 `dx-engine.exe`，阶段 5 打包时落为 `DroidExtend.Engine.exe`。
- 未迁移的 7 类请求按服务层边界返回 `not_migrated`；`session_state` 等只读查询已可用，但真正开始投屏仍由 UI 进程完成，直到阶段 5 切换。
- `cancel` 的 `RequestId` 目标当前返回 `NotFound`（每连接同步处理，没有可取消的在途请求）；`TaskId` 目标真实生效。
- `instance.rs` 的单实例互斥为每用户 `Local\` 命名空间；跨会话（服务/其它用户）可见性问题随阶段 7/9 的安装与启动方式再评估。

## 10. 留给阶段 5 的接口

- UI 用 `IpcClient::connect` + `hello` + `snapshot` 接入；事件循环 `next_event`；断线后 `reconnect()` 重做握手与快照。
- 拉起 Engine：`dx-engine.exe --pipe <default_pipe_name()> --data-dir <数据目录>`（或默认路径）；等待 `hello` 成功即 Ready；退出时发送 `engine_shutdown { grace_ms, reason }` 并等待进程退出。
- 阶段 5 需把 `gui.rs` 的会话起停、APK/驱动安装、显示修复与两项诊断迁入对应服务，替换 `not_migrated` 分支。
