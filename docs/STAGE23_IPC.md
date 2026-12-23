# 阶段 3：IPC 传输层 dx-ipc

> 依据：《DroidExtend 双进程拆分与接口设计阶段任务（修订版 v2）》§5；协议基线 [ENGINE_PROTOCOL.md](ENGINE_PROTOCOL.md)。英文版：[STAGE23_IPC.en.md](STAGE23_IPC.en.md)。

## 1. 范围与边界

- 新 crate `rust/dx-ipc`：Windows Named Pipes 上的 UI ↔ Engine 传输层——分帧、客户端/服务端、请求-响应匹配、事件队列、超时、取消、断线、重连与对端校验。
- 只依赖 `dx-engine-protocol`（信封、请求、响应、事件）与 `serde_json`；不依赖任何业务 crate、WebView/窗口库或异步运行时。线程模型全部是阻塞线程 + 显式超时。
- 仅支持 Windows（非 Windows 直接 `compile_error!`）；所有句柄、Overlapped I/O 与安全描述符在 `transport.rs` 内用 Win32 FFI 实现，不引入 `windows`/`windows-sys` 依赖。
- 本阶段不包含 Engine 进程入口、服务层、握手编排（Hello 协商与重连后拉取 snapshot 由阶段 4/5 的 Engine 与 UI 调用方完成），也不包含视频/高频通道（阶段 6 给结论）。

## 2. 模块布局

| 文件 | 内容 |
| --- | --- |
| `src/transport.rs` | `PipeListener`/`PipeStream`、SID-only DACL、`current_user_sid()`、`default_pipe_name()`、`validate_pipe_name()`、Overlapped 读写、`shutdown()`、`server_peer()`/`client_peer()` |
| `src/framing.rs` | `u32 LE` 长度前缀 + UTF-8 JSON 信封；`FrameReader` 处理部分读取/部分写入/EOF/中断；编码前与解码前长度检查 |
| `src/connection.rs` | `Connection`、`Transport` trait、读线程、`InboundQueue`、`IpcStats`、`fail()` |
| `src/pending.rs` | `PendingTable`（有界、按 `request_id` 匹配、超时、`fail_all`）与 `PendingWaiter` |
| `src/events.rs` | `EventQueue`（有界）、`EventFrame`、`PushOutcome`、按事件类别的合并/丢弃/背压 |
| `src/client.rs` | `ClientConfig`、`IpcClient`：连接、`call*`、`next_event`、`reconnect`、`close`、`stats` |
| `src/server.rs` | `ServerConfig`、`IpcServer`：绑定、接受线程、连接上限、`accept`、`shutdown`、`active_connections` |
| `src/limits.rs` | `IpcLimits` 与默认值、`validate()` |
| `src/error.rs` | `IpcError`：分类、`retryable`、`is_disconnected`、源错误链 |
| `src/lib.rs` | 重导出与 `CRATE_NAME`/`RESPONSIBILITY`/`VERSION` |
| `tests/pipe.rs` | 真实命名管道集成测试（13 个） |

## 3. 管道命名、ACL 与安全边界

- 默认管道名：`\\.\pipe\DroidExtend.Engine.<当前用户 SID>`（`default_pipe_name()`）；测试与诊断可用 `\\.\pipe\DroidExtend.*`。`validate_pipe_name()` 只接受 `\\.\pipe\` 前缀、无额外反斜杠、长度受控的名字。
- 服务端首次创建带 `FILE_FLAG_FIRST_PIPE_INSTANCE`，同一名字不会被第二个 Engine 重复绑定；后续实例逐个创建（`PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT`）。
- 安全描述符只授予当前用户 SID 完全访问（`D:P(A;;GA;;;<SID>)`），并设置 `PIPE_REJECT_REMOTE_CLIENTS`，默认拒绝远程客户端。
- 对端校验：服务端在 `accept` 后读取客户端 PID（`GetNamedPipeClientProcessId`），打开进程令牌取 `TokenUser` SID，与当前用户 SID 比对；不同用户或校验失败直接关闭并记 `rejected_peer` 日志/统计。客户端同样校验服务端 PID 的令牌 SID，结果在 `peer()` 可见。
- 不暴露任意命令执行、任意文件访问或任意进程启动接口；线上只承载 `dx-engine-protocol` 的强类型信封，未知/非法信封按协议错误断开。

## 4. 分帧与限制

- 帧 = `u32 LE` 长度前缀 + UTF-8 JSON（`Envelope`，由 `dx-engine-protocol` 校验）。默认最大帧负载 8 MiB（`DEFAULT_MAX_FRAME_BYTES`），可经 `IpcLimits` 配置。
- 读端先读前缀再按上限检查：超限不读取负载，直接以 `FrameTooLarge { len, max }` 失败并断开、记日志；帧过短/非法 JSON/信封校验失败 → `InvalidFrame` 或 `Protocol(ProtocolError)`。
- 读写都循环处理部分完成与 `ERROR_MORE_DATA`/中断；写锁串行化整帧写入，避免两帧交错。对端关闭 → `Disconnected`。
- 默认限制（`IpcLimits::default()`）：

| 限制 | 默认值 |
| --- | --- |
| `max_frame_bytes` | 8 MiB |
| `max_pending_requests` | 64 |
| `max_event_queue` | 256 |
| `max_connections` | 2（1 个 UI + 1 个诊断） |
| `max_inbound_requests` | 64 |
| `request_timeout` | 30 s |
| `connect_timeout` | 3 s |

`validate()` 拒绝 0 值、过小/越界的限制（`InvalidConfig`）。

## 5. 连接与并发模型

- 每条连接：一个读线程阻塞在管道读上，解帧后分发：
  - `response` → 按 `request_id` 完成 `PendingTable` 中对应等待者；未匹配（迟到/重复）响应只计数并记日志，不破坏连接；
  - `event` → 推入有界的 `EventQueue`；
  - 服务端收到 `request` → 推入有界的 `InboundQueue`，由 Engine 侧 `Connection::recv_request(timeout)` 取出处理；取消请求由服务端按 `CancelRequest.target`（`Request(RequestId)` 或 `Task(TaskId)`）回复 `CancelAck`，结果语义沿用协议 `CancelOutcome`（`Cancelled` / `NotFound` / `AlreadyCompleted` / `TooLateRunsToCompletion`）。
- 写端用互斥量串行化整帧；响应和事件共用同一条管道但由读线程独立分发，事件不会阻塞响应匹配。
- 客户端 API：`IpcClient::connect(config)` / `connect_default()`、`call`、`call_timeout`、`call_with_key`（幂等键）、`call_data`、`next_event(timeout)`、`reconnect()`、`close()`、`is_connected()`、`peer()`、`stats()`。
- `IpcStats`（每连接）统计发送/匹配/迟到/重复响应、事件入队/合并/丢弃/背压次数与 `last_error`；`ServerStats` 统计接受/拒绝连接与握手。

## 6. 事件通道（有界队列 + 按类别策略）

- `Event` 的投递策略来自 `dx-engine-protocol`（`Event::delivery()`）：
  - `Coalesce`：满时替换同类未消费事件（保留最新），队列不增长；
  - `Droppable`：队列满时直接丢弃新事件并计 `dropped`；
  - `MustDeliver`：队列满时生产者阻塞等待消费者腾出空间（背压），不丢事件、保持顺序。
- `next_event(timeout)` 按入队顺序取出 `EventFrame { seq, event }`；队列关闭（断线/关闭）后阻塞者被唤醒并得到 `Disconnected`。
- 超过最大队列长度的事件一定被上述三种策略之一处理，不存在无界增长。

## 7. 超时、取消、断线、重连

- 请求超时：`call_timeout` 或默认 `request_timeout`；到期后从 `PendingTable` 移除并返回 `IpcError::Timeout { request_id, after_ms }`；之后到达的迟到响应被忽略并计 `late_responses`。
- 取消：调用方发送 `Request::Cancel`（带 `target`），服务端返回 `ResponseData::Cancel(CancelAck { outcome, .. })`；`outcome` 明确区分已取消、找不到、已完成、太晚（继续执行）。
- 断线（对端关闭、进程退出、管道错误、超限帧、协议错误）：`Connection::fail()` 只记录第一个原因，随后 `PendingTable::fail_all()` 使所有在途请求得到 `IpcError::Disconnected`，事件队列关闭；`stats.last_error` 保留原始原因（例如帧超限原因），不会被反应性关闭覆盖。
- 重连：`IpcClient::reconnect()` 丢弃旧连接、重新打开管道并建立新连接（统计清零）；握手（`Hello`/版本协商）与 `Snapshot` 拉取由调用方重做（阶段 5 的 UI Bridge 负责）。

## 8. 错误模型（`IpcError`）

| 类别 | 变体 |
| --- | --- |
| 传输/管道 | `Io { context, message }`、`Disconnected`、`Pipe(String)` |
| 超时 | `Timeout { request_id, after_ms }`、`ConnectTimeout { pipe_name, after_ms }` |
| 帧/协议 | `FrameTooLarge { len, max }`、`InvalidFrame(String)`、`Protocol(ProtocolError)` |
| 对端返回 | `Remote(ProtocolError)`（`source()` 链指向协议错误） |
| 本地约束/安全 | `PeerRejected(String)`、`PendingFull { .. }`、`InvalidConfig(String)` |

## 9. 测试

- 单元测试（23）：长度前缀往返、部分读写/中断重组、截断帧/坏前缀/超限帧（不读负载）、非法信封、队列合并/丢弃/背压/关闭唤醒、`PendingTable` 匹配/超时/满/`fail_all`、管道名校验、SID 形状、默认限制与非法限制、错误分类。
- 真实命名管道集成测试（`tests/pipe.rs`，13）：
  1. `snapshot_round_trip_and_peer_identity` — 文本/字节往返、服务端业务线程、snapshot 请求与对端身份；
  2. `fragmented_frames_are_reassembled_and_answered` — 手工分片发送（含拆在长度前缀中间）；
  3. `concurrent_requests_are_matched_to_their_waiters` — 多线程并发请求各自匹配自己的响应；
  4. `timed_out_request_is_removed_and_late_response_is_unmatched` — 超时后迟到响应被忽略、连接仍可用；
  5. `oversized_frame_disconnects_the_connection` — 超限帧由服务端拒绝并断开，`last_error` 保留原因；
  6. `events_are_coalesced_and_must_deliver_events_are_kept_in_order` — 合并与必达事件保序；
  7. `must_deliver_events_apply_backpressure_instead_of_dropping` — 必达事件背压不丢；
  8. `max_connections_are_enforced_and_freed_when_a_connection_closes` — 连接上限与关闭后释放槽位；
  9. `missing_server_times_out_and_busy_pipe_name_is_rejected` — 无服务端连接超时、重名绑定被拒；
  10. `dropping_the_server_fails_pending_requests_and_client_reconnects` — 服务端崩溃/失联使 pending 全部失败，客户端重连后统计重置；
  11. `duplicate_responses_are_ignored_and_do_not_break_the_connection` — 重复响应的错配检测；
  12. `cancel_request_returns_a_cancel_ack_and_idempotency_key_reaches_the_server` — 取消结果与幂等键透传；
  13. `too_many_pending_requests_are_rejected_locally` — 本地在途请求上限。
- 验收结果：`cargo test -p dx-ipc` 全绿（23 + 13，0 failed）；`cargo clippy -p dx-ipc --all-targets -- -D warnings` 通过；`cargo fmt --all --check` 通过。

## 10. 留给后续阶段的接口

- 阶段 4（Engine）：用 `IpcServer::bind(ServerConfig)` 绑定 `default_pipe_name()`，`accept` 后为每条连接启动分发线程，从 `Connection::recv_request` 取请求，调用服务层并用 `Connection::send(&Envelope)` 发送响应/事件信封；生命周期与 `shutdown()` 由 Engine 入口管理。
- 阶段 5（UI）：用 `IpcClient::connect` 连接，首次 `Hello` 协商版本与能力，再拉 `Snapshot`；事件循环调用 `next_event`；断线后 `reconnect()` + 重握手 + 重拉 snapshot。
