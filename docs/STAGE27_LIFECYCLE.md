# 阶段 7：进程生命周期、恢复与稳定性

> 依据：《DroidExtend 双进程拆分与接口设计阶段任务（修订版 v2）》§9（阶段 7）；架构基线 [STAGE21_ARCHITECTURE.md](STAGE21_ARCHITECTURE.md)（决策 D2、D5）；协议基线 [ENGINE_PROTOCOL.md](ENGINE_PROTOCOL.md)；前置阶段 [STAGE25_UI_BRIDGE.md](STAGE25_UI_BRIDGE.md)、[STAGE26_VIDEO_CHANNEL.md](STAGE26_VIDEO_CHANNEL.md)。英文版：[STAGE27_LIFECYCLE.en.md](STAGE27_LIFECYCLE.en.md)。

## 0. 结论摘要

- **状态机闭合**：Engine 侧 `Starting → Ready → Draining → Stopping → Stopped`（协议 `EngineLifecycle`，未知值 `Unknown`）；UI 侧 `Starting / Connected / Disconnected / Reconnecting / Incompatible`（`dx-shell::EngineState`）。阶段 7 补齐了此前缺失的崩溃检测、退出原因记录、Windows 注销/关机/休眠处理、重复 Engine 防护与管道异常断开处理。
- **退出原因与诊断全链路**：Engine 在 `begin_shutdown` 记录 `exit_reason`（空闲关闭 / UI 关闭 / `engine_shutdown` / Windows 会话结束），进程退出日志新增 `pid / version / uptime_ms / exit_reason`；`ui_boot` 新增 `started_at_ms`（`#[serde(default)]`，向后兼容）；UI 的 `ui_snapshot.engine` 新增 `pid / version / protocol / started_at_ms / crashes / restarts / last_exit / mem_bytes / cpu_ms / active_processes`，设置页新增「引擎进程」诊断卡片。
- **崩溃检测与重启**：UI 的 link worker 在每次连接尝试前用 `Child::try_wait` 检测 Engine 子进程退出，非零退出且此前已连接过计为一次崩溃（`crashes`），有连接历史后的重新拉起计为重启（`restarts`），退出状态写入 `last_exit` 与日志；重连采用 250 ms → 2 s 的指数退避；连续 6 次连接失败（`MAX_FAILED_CONNECTS`）强制结束子进程，连续 3 次启动即退出（`MAX_SPAWN_EXITS`）判为 `Disconnected`（「等待已有引擎实例响应…」）。
- **防重复 Engine**：保留每会话互斥体（`InstanceGuard`）；新增启动前管道探测 `engine_alive_on_pipe`（只连接后立即关闭，不发 `hello`，不计入 UI 连接数），若已有存活 Engine 在服务管道则**静默以 0 退出且不绑定管道**。UI 单实例激活仍归 launcher / `dx-shell::single`。
- **注销 / 关机 / 休眠**：把原 `dx-shell/src/winhook.rs` 的会话钩子迁到 `dx-core::session`（`SessionHook` / `SessionEvent` / `session_event_from_message`），Engine 启动一个独立 `dx-engine-session` 线程接收消息：`WM_QUERYENDSESSION` 记日志、`WM_ENDSESSION` 走 `PowerOff` 关闭流程（宽限 1.2 s，低于系统注销时限）、挂起/恢复记日志；UI 侧同一钩子记录日志并触发关闭。`ui_shutdown { reason: power_off }` 同样使用 1.2 s 宽限。
- **管道残留与异常断开**：命名管道对象随最后一个句柄/进程退出由 OS 回收，不存在可遗留的内核对象；Engine 启动时的 `engine_alive_on_pipe` 探测保证不会与残留/存活实例争抢管道名；半帧、截断帧、客户端被强杀等情况由 `dx-ipc` 与 Engine 连接循环兜底——客户端断开只清理该连接，服务继续运行（新增 `partial_frame_and_abrupt_close_leave_the_engine_serving` 测试）。
- **Job Object 仅作记账**：新增 `dx-core::job::JobAccounting`（`create` / `assign_pid` / `query`），创建时**不带 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`**；UI 只对**自己拉起的** Engine 子进程建 Job 并每 2 s 读峰值内存/CPU，关闭句柄不会杀 Engine 或后续子进程（`job_is_created_without_kill_on_close` 测试）。接管已有 Engine 时没有子进程句柄，因此不提供内存/CPU 记账（UI 仍显示 PID/版本/启动时间）。
- **验证**：`cargo test --offline --workspace` → exit 0；`cargo xtask check` → **PASS（53 suites；1666 passed；0 failed；6 ignored）**。新增测试 14 个：`dx-core` 6 个（Job 3 + 会话钩子 3）、`dx-engine/tests/pipe.rs` 5 个真实二进制/管道场景、`dx-app/tests/link.rs` 3 个诊断字段断言扩展（测试数不变）。

## 1. 范围与边界（任务 v2 §9）

任务原文要点：

- 状态机：Engine Stopped / Starting / Ready / Busy / Stopping / Crashed；UI Connecting / Connected / Reconnecting / Incompatible。
- 实现：Engine 启动、Ready 等待、IPC 连接、正常停止、崩溃检测、重启；UI 重启后发现已有 Engine 并接管。
- 防止重复 Engine 实例；关闭期间拒绝新任务；运行中任务按取消/等待/安全终止策略处理。
- 处理 Windows 注销、关机、休眠恢复；处理管道残留与异常断开（首连前清理旧实例残留命名对象）。
- 记录 Engine PID、启动时间、版本、退出原因到日志与 UI 诊断。
- Job Object：不使用 KILL_ON_JOB_CLOSE；可用作资源记账/子进程分组，但不得自动杀 Engine；避免误杀其他 DroidExtend 组件或用户进程。
- 测试：杀 UI、杀 Engine、同时启动两个 UI、重启 UI 接管、关机模拟、管道异常断开。
- 交付：生命周期状态机、启动/关闭流程、崩溃恢复流程、重启与孤儿进程测试、日志与诊断信息。
- 验收：集成测试通过 + 手工场景记录。

本阶段**未**改动 Wire 协议编号、`hello` 握手语义、`dx-ipc` 帧格式、前端命令契约、安装器与版本号；未发版。`ui_boot` 只增加一个带默认值的字段。

## 2. 状态机

### 2.1 Engine 进程（`dx_engine_protocol::EngineLifecycle` / `dx-engine`）

| 状态 | 进入时机 | 行为 |
| --- | --- | --- |
| `Starting` | `Engine::new` 初始值、进程启动阶段 | 初始化服务、加载设置、绑定管道；`ui_snapshot` 的 `engine.state` 在握手后由 UI 侧显示为 `connected` |
| `Ready` | `Engine::mark_ready()`（管道已绑定、会话监视已启动）后 | 正常服务请求 |
| `Draining` | `begin_shutdown` 首次进入 | 新请求返回 `busy`（`draining_engine_rejects_new_requests_with_busy`）；任务表 `drain(grace)` |
| `Stopping` | 宽限期结束 / 任务清空后 | `cancel_all()` 取消残留任务，结束投屏会话 |
| `Stopped` | `Core::request_shutdown()` 前 | 向已连接客户端推送最后一个 `EngineState` 事件后断开，主线程 `wait_shutdown` 返回，进程退出 |

命令层状态（`Request::EngineShutdown { grace_ms, reason }`）会直接请求关闭，宽限钳制在 30 s 内（`MAX_SHUTDOWN_GRACE`）；`ui_shutdown { reason: quit | power_off }` 先让 `GuiBackend::shutdown(reason)` 停掉会话/采集，再进入 `begin_shutdown`。

### 2.2 UI 侧（`dx_shell::EngineState`，写入 `ui_snapshot.engine.state` 与诊断卡片）

| 状态 | 含义 | 进入条件 |
| --- | --- | --- |
| `starting` | 正在启动 Engine 并等待握手 | 首次连接失败后已拉起 Engine 子进程；或已有子进程尚在启动 |
| `connected` | 握手成功、请求可达 | `hello → ui_boot → ui_snapshot` 均成功（`epoch += 1`，缓存 `pid/version/started_at_ms/protocol`） |
| `reconnecting` | 连接断开或 Engine 正在关闭，退避重连中 | 已连接过之后断开（`on_disconnect`）、`hello` 返回 `busy`、或子进程退出后重新拉起 |
| `disconnected` | 无可用 Engine 且启动多次失败 | 未连接过历史且连续 3 次「启动即退出」；或 Engine 可执行文件缺失/启动失败 |
| `incompatible` | 协议主版本不兼容 | `hello` 返回 `VersionIncompatible`（每 3 s 重试一次，界面提示更新） |

重连退避：`RECONNECT_MIN = 250 ms`，每次 ×2 直至 `RECONNECT_MAX = 2 s`；拉起子进程后 120 ms 再次尝试（`SPAWN_RETRY`）；单次连接尝试超时 700 ms（`CONNECT_ATTEMPT`）；每次握手请求超时 5 s（`QUERY_TIMEOUT`）。

## 3. 启动、关闭与崩溃恢复流程

### 3.1 Engine 启动（`rust/dx-engine/src/main.rs`）

1. 解析参数（`--engine` / `--pipe` 为引擎模式，其余进入 CLI 模式），加载路径与 `Logger`（前缀 `engine pid=<pid>`，日志文件 `<数据目录>/logs/engine.log`，带滚动与两级缓冲，同步写入启动期错误文件 `write_startup_error`）。
2. `InstanceGuard::acquire` 获取每会话互斥体（`Local\<管道名>.Mutex`）；已被占用则以 0 静默退出，保证同会话只可能有一个 Engine 进入后续步骤。
3. 解析管道名（`--pipe` 或 `dx_ipc::default_pipe_name()`），调用 `engine_alive_on_pipe(&pipe_name)`：连接成功说明已有存活实例在服务该管道（例如上一次 Engine 的互斥体已释放但管道实例尚在），记日志后 **exit 0，不绑定管道、不初始化服务**。
4. `Engine::new` 初始化 `Core`、日志环（4000 行）、事件枢纽、任务表、服务层，并加载 `settings.json`；安装 panic hook（把 panic 写进 Engine 日志）。
5. 把 `GuiBackend`（headless：无窗口/无 WebView/无托盘）挂到 Engine，启动后台线程（`start_background`），同步开机自启动项（`sync_autostart`）。
6. `EngineServer::bind_with` 绑定命名管道；失败时写启动错误文件并 `EXIT_FAILURE`。
7. 调用 `Engine::spawn_session_watch()` 启动 Windows 会话/电源监视线程（失败只记 warn，不阻止启动）。
8. `mark_ready()` → `server.run()`；退出时记录日志：
   `engine process exiting (pid …, version …, uptime_ms …, exit_reason: …)`，并等待 drain 线程最多 5 s 完成 `Stopped` 转换。

### 3.2 关闭路径与宽限

| 触发 | `GuiBackend::shutdown` 原因 | `begin_shutdown` 宽限 | `exit_reason` 记录 |
| --- | --- | --- | --- |
| UI `ui_shutdown { reason: quit }`（用户退出 / 托盘退出） | `Quit` | 3 s（`DEFAULT_SHUTDOWN_GRACE`） | `ui shutdown completed` |
| UI `ui_shutdown { reason: power_off }`（UI 收到 `WM_ENDSESSION`） | `PowerOff` | 1.2 s（`POWER_OFF_SHUTDOWN_GRACE`） | `ui shutdown completed` |
| `engine_shutdown { grace_ms, reason }` | 不直接调用（由 Engine 停任务与会话） | `clamp(grace_ms, 0..=30 s)`，0 视作 3 s | `shutdown requested by UI ({reason:?})` |
| 最后一个 UI 断开且 30 s 内无重连且无会话（D5） | `Quit` | 3 s | `idle shutdown: no UI attached` |
| Windows 注销 / 关机（`WM_ENDSESSION`） | `PowerOff` | 1.2 s | `windows session ending` |
| 最后一个 UI 断开但仍有投屏会话 | — | 不退出（D5 宽限 30 s，`tick()` 在无 UI 且 `has_active_session()` 时暂停计时；再有 UI 连上则 `ui_connected()` 清零） | — |

`begin_shutdown` 的幂等由 `Core::shutdown_requested()` 保证；`ui_quit_started` 原子标志防止多个触发路径并行进入。首次原因写入 `exit_reason`（`get_or_insert_with`）；日志里还会打印请求来源文案（`ui requested application shutdown (…​)`、`ui shutdown completed`、`shutdown requested by UI (…)`、`idle shutdown: no UI attached`、`windows session ending`）。

### 3.3 崩溃检测、重启与接管（UI `rust/dx-shell/src/remote.rs`）

- **worker 线程**（专用 IPC 线程 `dx-shell-engine-link`）：负责连接、握手、15 ms 轮询事件、300 ms 周期快照（`SNAPSHOT_INTERVAL`）、命令队列、退避重连；UI 线程不阻塞等待 IPC，结果通过 tao 事件代理与共享缓存回到界面。
- **子进程退出检测**：每轮 `try_connect` 先 `child.try_wait()`。若上次已成功连接过（`had_connection`）且退出码非 0 → `crashes += 1`，日志「引擎进程已退出（…），异常退出，准备重启」；退出状态文本写入 `last_exit`；随后重新拉起 Engine 并把 `restarts += 1`。若从未连接成功就退出，则累计 `spawn_exits`，达到 3 次后 UI 不再拉起，显示 `disconnected` /「等待已有引擎实例响应…」。
- **连接失败**：若 UI 是拉起子进程的一方，每次失败 `failed_connects += 1`，达到 6 次后 `kill_child()` 结束这个不健康的子进程并重新开始；失败后按 250 ms→2 s 指数退避。
- **接管**：UI 启动时先尝试连接现有管道（`IpcClient::connect`），成功即直接用 `hello → ui_boot → ui_snapshot` 接管（`link_takes_over_an_engine_that_is_already_running`），不重复拉起；此时没有子进程句柄，不提供内存/CPU 记账。
- **关闭时**：`ui_shutdown` 发送后 worker 置 `shutdown_sent`，断开即退出循环；最多等待 5 s（`EXIT_WAIT`）让 Engine 进程退出；launcher 等待 GUI 结束。UI 被强杀时 Engine 由 §3.2 的空闲规则自行退出。
- **无孤儿 Engine**：正常 UI 退出通过 `ui_shutdown` 让 Engine 关停；UI 崩溃/被强杀则由「无 UI 30 s 且无投屏会话」规则兜底；有投屏会话时 Engine 保持运行，等待新 UI 接管（D5）。

## 4. Windows 会话事件（注销 / 关机 / 休眠恢复）

原 `dx-shell/src/winhook.rs` 的隐藏窗口钩子整体迁移到 `dx-core/src/session.rs`（`SessionEvent { QueryEndSession, EndSession, PowerSuspend, PowerResume }`、`session_event_from_message(msg, wparam)`、`SessionHook::spawn()` 返回 `(hook, Receiver<SessionEvent>)`、`post_message` / `find_hook_window_for_pid`），`dx-shell` 只保留薄封装（`winhook.rs` 从 358 行删到 ~40 行）。

- Engine：`spawn_session_watch()` 起 `dx-engine-session` 线程，250 ms 轮询通道并在 `shutdown_requested()` 时退出。`QueryEndSession` 只记日志（允许系统继续）；`EndSession` 记 warn 并进入 `begin_session_end()`（`PowerOff` 原因 → `GuiBackend::shutdown` → `begin_shutdown(1.2 s, "windows session ending")`）；`PowerSuspend` / `PowerResume` 记日志。
- UI：同一 `SessionHook` 投递事件到界面状态机，`QueryEndSession`/`EndSession`/挂起/恢复都写 UI「引擎」日志；`EndSession` 触发 `begin_shutdown(PowerOff)`，向 Engine 幂等发 `ui_shutdown { reason: power_off }`。
- 测试：`maps_session_messages`（消息 → 事件映射）、`hook_thread_starts_and_stops`（真实隐藏窗口线程）、`hook_window_forwards_end_session`（`post_message` 投递）；`dx-engine/tests/pipe.rs` 的 `session_end_message_requests_engine_shutdown` 用 WIN32 `PostMessageW(WM_ENDSESSION)` 驱动真实 Engine 进程确认 1.2 s 宽限内退出并写日志。

## 5. 管道残留、重复实例与异常断开

- **重复 Engine**：互斥体（`InstanceGuard`）+ 启动前 `engine_alive_on_pipe` 双重防护；后者纯探测，不发 `hello`，不占用 UI 连接计数；`second_engine_binary_exits_quietly_when_another_serves_the_pipe` 验证第二个 Engine 进程以 0 退出且不替换原实例。
- **残留命名对象**：Windows 命名管道没有文件系统残留，最后一个句柄关闭后名称即消失。因此「首连前清理残留」在这里等价于「启动时探测管道是否仍有活实例」：探测到活实例则退出，探测不到则重新绑定（OS 允许同名管道重新创建）。
- **异常断开**：`partial_frame_and_abrupt_close_leave_the_engine_serving` 先发半帧、再直接关闭句柄，然后新建正常客户端完成握手，确认旧连接的清理不会影响服务；`call_after_client_close_fails_with_disconnected_error` 验证已关闭的客户端侧错误；`dx-ipc` 侧断线时 pending 请求按断开失败。
- **同时启动两个 UI**：UI 单实例门（launcher 互斥体 + 已有窗口激活，`dx-shell::single::activate_existing`）在阶段 5 已保留；阶段 7 未改其行为（`dx-app/tests/launcher.rs` 的 `classification_separates_local_and_forwarded_commands` 等仍通过）。

## 6. 日志与诊断

### 6.1 日志字段

- Engine 日志前缀含进程名与 PID（`engine pid=…`），日志文件在数据目录 `logs/engine.log`（滚动），同时进 Engine 环形缓冲（4000 行）。
- 启动：`engine bootstrap (version …, pid …)`、`singleton mutex acquired: …`、`engine services ready (pid …, version …, started_at_ms …); data dir …`、`ui backend attached; ui exe …`、`engine ipc server listening on …`、`session watcher started (WM_ENDSESSION / power events)`；被单实例或管道探测拦下时分别记 `another Engine instance already owns this session; exiting` / `another Engine instance is already serving <pipe>; exiting without binding`。
- 关闭：`begin_shutdown` 原因、`shutdown grace elapsed; cancelling remaining tasks`（超时强制取消）、退出汇总 `engine process exiting (pid …, version …, uptime_ms …, exit_reason: …)`。
- UI 日志（`dx-shell` 的 `log_store`）：连接成功「已连接引擎 v… (pid …)，协议 1.0」、断连「引擎连接已断开：…」、异常退出「引擎进程已退出（…），异常退出，准备重启」、会话事件与 `ui_shutdown` 记录；通过 `ui_logs` 进入界面日志。

### 6.2 UI 诊断数据（`ui_snapshot` 的 `engine` 对象）

`ui_boot` 返回 `UiBootReply { dark, close_action, geometry, lang, version, pid, started_at_ms }`；UI 缓存并合成 `ui_snapshot.engine`：

| 字段 | 含义 |
| --- | --- |
| `state` / `detail` / `epoch` / `lang` | 连接状态机（§2.2）、说明文字（中文）、连接纪元（每次握手 +1，用于前端丢弃旧响应）、语言 |
| `pid` | 当前 Engine 进程 PID（未连接为 `null`） |
| `version` | Engine 版本（`ui_boot.version`） |
| `started_at_ms` | Engine 进程启动时间（Unix 毫秒，`ui_boot.started_at_ms`） |
| `protocol` | 协商后的协议版本（`1.0`） |
| `crashes` | 已连接过之后非零退出（或被杀）的次数 |
| `restarts` | 已连接过之后重新拉起 Engine 的次数 |
| `last_exit` | 上一次 Engine 进程退出的状态文本（如 `exit code: 1 (0x00000001)`） |
| `mem_bytes` / `cpu_ms` / `active_processes` | 仅当 UI 自己拉起 Engine 时由 Job 记账提供：峰值内存（字节）、用户+内核 CPU 毫秒、Job 内活动进程数 |

设置页（`web/app.js` 的引擎卡片）新增「引擎进程」分区：状态、进程（`PID …，v…，协议 …`）、启动时间（本地时间）、内存（峰值，MB）、CPU 时间（秒）、重启（异常退出 N 次，重启 N 次）、上次退出。

### 6.3 Job Object 资源记账（`rust/dx-core/src/job.rs`）

- `JobAccounting::create()` 创建匿名 Job，**不使用 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`**（`job_is_created_without_kill_on_close` 通过 `QueryInformationJobObject(JobObjectExtendedLimitInformation)` 断言标志位未设置）。
- UI 拉起 Engine 子进程后 `assign_pid(child.id())` 把子进程（及其后续子进程，如 ffmpeg/adb）放入 Job；`query()` 返回 `JobStats { total_user_ms, total_kernel_ms, peak_memory_bytes, active_processes, … }`，每 2 s（`STATS_INTERVAL`）刷新进 UI 缓存；句柄关闭（`Drop`）只是不再记账，**不会**终止 Engine 或任何进程。
- 错误路径干净：未知 PID `assign_pid` 返回 false（`assigning_an_unknown_process_fails_cleanly`）。接管既有 Engine 时 `job = None`，`mem_bytes/cpu_ms` 缺省，前端不显示这两行。

## 7. 测试与验证

### 7.1 新增测试

- `rust/dx-core/src/job.rs`：`job_is_created_without_kill_on_close`、`job_reports_the_assigned_process`、`assigning_an_unknown_process_fails_cleanly`。
- `rust/dx-core/src/session.rs`：`maps_session_messages`、`hook_thread_starts_and_stops`、`hook_window_forwards_end_session`。
- `rust/dx-engine/tests/pipe.rs`（13 个，新增 5 个）：
  - `last_ui_disconnect_shuts_down_idle_engine_without_session`：断开唯一 UI 且无会话 → 真实 Engine 进程在空闲窗口内退出并写日志；
  - `session_end_message_requests_engine_shutdown`：向 Engine 的钩子窗口投递 `WM_ENDSESSION` → 进程按会话结束路径退出；
  - `second_engine_binary_exits_quietly_when_another_serves_the_pipe`：第二个 Engine 进程静默 exit 0、原实例继续服务；
  - `partial_frame_and_abrupt_close_leave_the_engine_serving`：半帧 + 强制断开后服务不受影响；
  - `shutdown_grace_cancels_stuck_tasks_and_records_exit_reason`：宽限耗尽时取消卡住的任务并在退出日志里记录 `exit_reason`。
- `rust/dx-app/tests/link.rs`（3 个测试，扩展断言）：接管与崩溃重启后 `ui_snapshot.engine` 的 `protocol / started_at_ms / version / crashes / restarts / last_exit / mem_bytes` 均与预期一致（重启测试会真实 `taskkill` Engine 子进程，验证崩溃计数 ≥ 1 与重启计数 ≥ 1，以及 Job 峰值内存 > 0）。

### 7.2 三场景验证对照

| 任务要求的场景 | 自动化覆盖（本阶段） | 说明 |
| --- | --- | --- |
| 杀 Engine（崩溃恢复） | `link_restarts_the_engine_after_it_dies` | 真实拉起 `dx-engine.exe`、杀掉后由 link 自动重启、重新握手，并断言 `crashes/restarts/last_exit/mem_bytes` |
| UI 重启接管 | `link_takes_over_an_engine_that_is_already_running` | 先运行真实 Engine，再建 `EngineLink`，断言复用同一 PID 与新诊断字段 |
| Engine 未启动 / 可执行文件缺失 | `missing_engine_executable_reports_disconnected_status`、`link.rs` 的按需拉起路径 | 未找到 Engine 时状态为 `disconnected` 且说明原因；正常路径由 link 主动拉起 |
| 杀 UI / 同时启动两个 UI | `session_end_message_requests_engine_shutdown`、`last_ui_disconnect_shuts_down_idle_engine_without_session`；既有 launcher/single 测试 | Engine 侧只感知连接关闭并按 D5 退出；UI 单实例由 launcher 保证 |
| 关机 / 注销模拟 | `hook_window_forwards_end_session`（消息路径）、`session_end_message_requests_engine_shutdown`（真实 Engine）、`maps_session_messages`（休眠/恢复映射） | 未真正注销系统，用真实 `WM_ENDSESSION` 消息投递到 Engine 的会话钩子窗口模拟 |
| 管道异常断开 | `partial_frame_and_abrupt_close_leave_the_engine_serving`、`call_after_client_close_fails_with_disconnected_error` | 半帧 + 强杀连接后服务仍可用 |

> **手工 GUI 场景说明**：本环境无法进行真实的桌面鼠标点击与 UAC 交互，因此「人工点开界面 → 杀进程 → 观察界面提示」的纯 GUI 走查未由代理执行；上表用真实 Engine 二进制 + 真实命名管道 + 真实 `taskkill`/`WM_ENDSESSION` 的集成测试覆盖同一路径，界面显示字段由 `ui_snapshot.engine` 的快照断言保证。如需人工走查，可按 [STAGE25_UI_BRIDGE.md](STAGE25_UI_BRIDGE.md) §7 的三场景步骤操作，设置页「引擎进程」分区会直接显示状态、PID、启动时间、重启次数与上次退出。

### 7.3 门禁（2026-12-24）

- `cargo test --offline --workspace` → exit 0（全通过；各套件 `test result: ok`）。
- `cargo xtask check`（`rust/` 目录）→ **PASS；53 suites；1666 passed；0 failed；6 ignored**。
- 首次 `cargo xtask check` 时 `dx_update` 有 1 个安装器测试偶发失败（57 passed / 1 failed / 4 ignored）；单独 `cargo test --offline -p dx-update` 为 58 passed / 4 ignored，随后整套 `cargo xtask check` 通过；该测试为文件/进程时序敏感，与本阶段改动无关（本阶段未改 `dx-update`）。
- 编译检查：`cargo check --offline -p dx-core -p dx-shell -p dx-engine -p dx-app --tests` → exit 0。

## 8. 未改变的部分与偏差

- **协议版本未升**：`dx-engine-protocol` 仍为 1.0；`UiBootReply` 仅新增 `#[serde(default)] started_at_ms`，旧对端反序列化缺省为 0，UI 侧按「未知」处理（不显示启动时间）。
- **没有新增请求类型**；`ui_snapshot.engine` 的额外字段是在既有 JSON 值内追加（前端只读、缺省安全）。
- **`dx-shell/src/winhook.rs` 精简**：钩子实现迁到 `dx-core::session`，`dx-shell` 保留同名薄包装以免动界面调用点；`dx-core` 新增 `pub mod job` 与 `pub mod session`（均 `#[cfg(windows)]`）。
- **Engine 启动的互斥体与管道探测顺序**：先获取互斥体再探测管道；两者竞争同一管道名时，互斥体失败者直接退出，互斥体成功者若探测到活实例也退出（理论上只在异常残留时出现），保证「至多一个服务实例」。
- **`UiShutdownReason::PowerOff` 宽限 1.2 s** 是经验值：低于 Windows 对 `WM_ENDSESSION` 的强杀时限，任务表会取消超时任务；实际等待是否被系统截断取决于机器负载。
- **已知限制**：UI 接管已有 Engine（不是自己拉起的）时不提供 `mem_bytes/cpu_ms`；UI 被强杀而 Engine 仍有投屏会话时会保持运行（符合 D5，测试覆盖无会话时自动退出）。
- **未发版**：版本仍为 3.3.2，所有改动已在 `main` 提交（见提交记录）。

## 9. 留给阶段 8

- 阶段 8 需要：独立构建 UI（`DroidExtend.exe`）与 Engine（`DroidExtend.Engine.exe`）的 xtask 命令、`set-version`/`verify-version` 覆盖两个 exe 与协议版本、两个 exe 的 `--version` 输出（应用版本 + 协议版本 + 构建提交）、启动握手与不兼容更新引导、更新/安装器停两个进程与重启、自启动任务与现有参数兼容、`dx-update` 归 Engine 后的更新流程。本阶段已把版本/启动时间/协议/PID/退出原因写进 `ui_boot`、`ui_snapshot.engine` 与 Engine 日志，为阶段 8 的版本与更新引导提供字段基础。

## 10. 交付清单

- 代码：`rust/dx-core/src/{job.rs,session.rs}`（新增）、`rust/dx-core/src/lib.rs`、`rust/dx-engine-protocol/src/responses.rs`（`UiBootReply.started_at_ms`）、`rust/dx-engine/src/{engine.rs,main.rs,server.rs}`、`rust/dx-shell/src/{remote.rs,gui.rs,lib.rs,winhook.rs}`、`rust/dx-shell/web/app.js`（引擎诊断卡片）、`rust/dx-engine/tests/pipe.rs`、`rust/dx-app/tests/link.rs`。
- 文档：本文件与 [STAGE27_LIFECYCLE.en.md](STAGE27_LIFECYCLE.en.md)；[ENGINE_PROTOCOL.md](ENGINE_PROTOCOL.md) / [ENGINE_PROTOCOL.en.md](ENGINE_PROTOCOL.en.md) 的 `UiBootReply` 字段同步；`README.md` / `README.en.md` 进展句加入阶段 7 链接；`开发日志.md` §91 与 `CHANGELOG.en.md` §91。
- 验收证据：§7 的测试、门禁输出与三场景对照；按用户 m08109 要求，阶段 7 完成并提交推送后停止，不进入阶段 8。
