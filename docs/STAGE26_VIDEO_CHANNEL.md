# 阶段 6：视频与高频数据通道结论

> 依据：《DroidExtend 双进程拆分与接口设计阶段任务（修订版 v2）》§8（阶段 6）；架构基线 [STAGE21_ARCHITECTURE.md](STAGE21_ARCHITECTURE.md)（§8 数据流、决策 D7）；协议基线 [ENGINE_PROTOCOL.md](ENGINE_PROTOCOL.md)；前置阶段 [STAGE25_UI_BRIDGE.md](STAGE25_UI_BRIDGE.md)。英文版：[STAGE26_VIDEO_CHANNEL.en.md](STAGE26_VIDEO_CHANNEL.en.md)。

## 0. 结论摘要

- **维持 D7 默认结论**：不引入新的视频数据通道，UI 不展示实时视频预览。视频路径保持「Engine 内采集/编码 → TCP `StreamServer`（`127.0.0.1:27183`）→ `adb reverse` → 手机 MediaCodec 解码显示」。IPC（命名管道）只承载控制、状态、指标、任务、日志、公告等 JSON 消息，**不传输视频帧、不中转、不复制原始帧**。
- **~10 Hz 状态/指标频率的 IPC 开销可忽略**（debug 构建，属性能上界）：
  - 传输层（真实命名管道 + 真实 `dx-engine-protocol` 信封，10 s/阶段）：`Event::Metrics`（285 B）单向延迟 p50 232 µs / p99 499 µs / 均值 249 µs（n=100）；`UiSnapshot`（真实快照尺寸 3050 B 载荷 → 3091 B 信封）10 Hz 往返 p50 418 µs / p99 774 µs（n=100）；**10 Hz 混合负载**下请求往返 p50 354 µs / p99 639 µs、事件延迟 p50 246 µs / p99 449 µs，0 丢帧、0 合并、0 超时。
  - 真实引擎（`Engine` + headless `GuiBackend` + `EngineServer`）：`UiSnapshot` 应答 **3138 B**，10 Hz 往返 p50 1.40 ms / p99 2.18 ms；UI 实际轮询节奏（300 ms，[`remote.rs`](../rust/dx-shell/src/remote.rs)）p50 1.29 ms；`EngineStatus`（350 B）10 Hz 往返 p50 402 µs。全程 113 帧入/113 帧出，**最大单帧 3138 B**，帧与请求一一对应（`responses_matched = requests_sent = 113`，`events_enqueued = 0`）。
  - 10 Hz 混合状态流量合计约 **34 KB/s（≈0.27 Mbit/s）**；若把 8 Mbit/s、60 fps 的视频码流塞进 IPC（base64+JSON 信封），约 **1.06 MB/s（≈8.5 Mbit/s），为状态流量的 ~31 倍、每秒多 60 条消息**，且协议层没有二进制帧类型。
- **现阶段不需要共享内存 / D3D 共享 / 独立数据通道**：无预览需求 + 状态频率低（至多 10 Hz、34 KB/s、亚毫秒至 2 ms 往返）。仅当出现「UI 内实时预览」新需求，且实测证明拷贝/解码成为可见瓶颈时才重新评估（门槛见 §7）。
- **无帧过 IPC 的证明**：依赖图（`dx-session` / `dx-media` / `dx-input` / `dx-protocol` 均不依赖 `dx-ipc` / `dx-engine-protocol` / `dx-engine`）、代码路径（`dx-session/src/session.rs` 的 `spawn_pump` → `server.put(&units)` → TCP）、协议类型（无二进制帧字段）、运行期基准统计（最大帧 3138 B 且全部与请求匹配）与既有 TCP 回环测试共同成立（§5）。
- 本阶段**文档独立**：未改运行时代码、协议、前端、依赖清单；只新增两个 `#[ignore]` 基准测试与 `docs/bench/stage26/` 原始数据，以及本报告与 README/日志同步。

## 1. 范围与边界

任务 v2 §8 原文要点：

- 默认结论（D7）：UI 不展示实时视频预览；视频从 Engine 的 FFmpeg 编码 → `adb reverse` → 手机端，不经过 IPC。
- 禁止：通过 JSON IPC 传输实时视频帧；让 UI 成为视频数据中转站；无必要地在 UI 与 Engine 之间复制原始帧；无性能测试引入 GPU 共享。
- 评估项：是否需要 UI 预览；预览能否走现有输出路径；共享内存 / D3D 共享 / 独立数据通道是否必要；缓冲区所有权与释放；Engine 崩溃或 UI 关闭时资源回收。
- 交付：数据流架构图、结论与理由、IPC 在状态/指标频率（约 10 Hz 量级）下的性能数据、未来若加预览的评估门槛、无帧过 IPC 的证明（代码审查 + 日志/抓包）。
- 验收：书面结论、数据流图、性能数据、审查证明。

本阶段按「形成书面结论即可」执行：新增两个手动基准（`#[ignore]`，不进入常规测试计时，但参与编译）、保存三份原始 JSON（环境、传输层、真实引擎）、写本报告与英文版、同步 README 与开发日志/英文变更日志。**未**改动运行时代码、Wire 协议、前端页面、安装器，**未**发起真实投屏或连接用户设备。

## 2. 数据流架构图

```text
Windows 主机（同一管理员会话）
┌──────────────────────────── Engine 进程（dx-engine / DroidExtend.Engine.exe）────────────────────────────┐
│                                                                                                          │
│  dx-media 采集/编码（ffmpeg 子进程或 DroidCapture.exe sidecar）                                            │
│       │ stdout：H.264 Annex-B Access Unit                                                                 │
│       ▼                                                                                                  │
│  dx-media::annexb 解析/Annex-B 切帧 → 有界帧队列（MediaCapture）                                           │
│       │                                                                                                  │
│       ▼                                                                                                  │
│  dx-session：`dx-session-pump` 线程  capture.get_units(PUMP_POLL)                                         │
│       │                                                                                                  │
│       ▼                                                                                                  │
│  dx-session::StreamServer::put(&units)   （单写者、每连接写锁、非阻塞 send + deadline/预算校验）            │
│       │ TCP 127.0.0.1:27183（DXS3/DXS2 握手 + `<IQ>` 帧头 + Annex-B 载荷）                                 │
│       │                                                                                                  │
│  控制/事件（EventHub）──▶ EngineServer（dx-ipc 服务端）◀── JSON 请求/响应/事件（命名管道）                  │
└───────┼───────────────────────────────────────────────────────────────────────────┼──────────────────────┘
        │ adb reverse tcp:27183 tcp:27183（视频隧道；触摸通道另走 input 端口）           │
        ▼                                                                           │
   Android 客户端：MediaCodec 解码 → Surface 上屏（手机是唯一显示端）                    │
                                                                                     │
┌──────────────────────────── UI 进程（dx-app / DroidExtend.exe）─────────────────────┼──────────────────────┐
│  Tao / Wry / WebView2 窗口 · 前端页面（8 页设置、状态卡片、公告）                     │                      │
│      ⇅  window.ipc.postMessage ⇄ `__dxResolve`（shim.js，命令名/结构不变）            │                      │
│  dx-shell::remote：worker 线程（专用 IPC 线程：读事件 / 发请求 / 超时；tao 事件代理回 UI 线程）│                  │
│      ⇅  `IpcClient`（dx-ipc）：hello → ui_boot → ui_snapshot（300 ms 轮询）/ ui_act / ui_logs / 事件         │
└─────────────────────────────────────────────────────────────────────────────────┴──────────────────────┘
```

要点：

- **视频面**：Engine 进程内部完成「采集/编码 → `StreamServer` → TCP」，再经 `adb reverse` 到手机；UI 进程不持有帧，也不解码/渲染视频。
- **控制/状态面**：UI 进程经命名管道与 Engine 通信，内容全部是 JSON 请求/响应/事件（状态、指标 ~10 Hz、任务、日志、公告、`ui_*` 桥兼容请求）。两条路径在物理上分离（命名管道 vs TCP），阶段 6 复核确认无交叉。

## 3. 评估项逐条结论

### 3.1 是否需要 UI 预览？—— 不需要（维持 D7）

- 产品形态：手机是唯一显示端，UI 是设置/控制中心（8 页设置与状态卡片、公告）；阶段 5 前端未引入任何视频渲染，也没有预览控件。
- 成本收益：预览意味着主机侧再解码一份 1080p+ 码流（或第二路编码输出），与采集/编码争抢 CPU/GPU 与延迟预算，直接与阶段 9 的资源目标冲突；且手机端链路仍需保留。
- 结论：不把预览纳入双进程拆分；如未来确有必要，按 §7 的门槛作为独立需求评审（新 ADR），不默认启用。

### 3.2 预览能否走现有输出路径？—— 不能直接复用

- 现有输出路径的产物是**已压缩的 H.264 Annex-B 码流**：`capture → StreamServer::put → TCP → adb reverse → 手机 MediaCodec`。主机端没有解码器实例，也没有把画面回送给 UI 的链路。
- 若要在 UI 内预览，需要新增主机侧解码/呈现路径（新解码器 + 新数据通路），或由手机回传画面（更差：增加一条上行视频通道）。两者都不是「现有输出路径」的零成本复用。
- 现有路径本身健康：`dx-session`/`dx-media` 与 IPC 零依赖（§5.1），阶段 5 的 UI 改造没有改动视频侧代码。

### 3.3 是否需要共享内存 / D3D 共享 / 独立数据通道？—— 现阶段都不需要

理由：

1. **无需求**：UI 不预览（§3.1）。
2. **状态/指标频率低、IPC 成本可忽略**：实测 10 Hz 混合负载下延迟亚毫秒至 2 ms 级、带宽约 34 KB/s（§4）；即使把轮询从 UI 实际的 3.3 Hz 提到 10 Hz，真实 `UiSnapshot`（3138 B）往返 p99 仍只有 2.18 ms（debug 构建）。
3. **把帧放进 IPC 在任何维度都更差**：

| 流量 | 频率 | 单条大小 | 带宽（实测 / 估算） |
| --- | --- | --- | --- |
| 10 Hz `UiSnapshot`（真实 3138 B JSON 应答） | 10 次/s | 3.1 KB | ~31 KB/s |
| 10 Hz `Event::Metrics`（285 B 信封） | 10 次/s | 0.29 KB | ~2.9 KB/s |
| **实测 10 Hz 混合合计** | 20 条/s | — | **~34 KB/s（0.27 Mbit/s）** |
| 假设视频帧进 IPC：8 Mbit/s H.264、60 fps、base64+JSON 信封 | 60 次/s | ~16.7 KB 原始 → ~22 KB | **~1.06 MB/s（~8.5 Mbit/s 净荷），≈ 状态流量的 31 倍、消息数 3 倍** |

4. **协议层事实**：`dx-engine-protocol` 只依赖 `serde`/`serde_json`；`Request` / `ResponseData` / `Event` 中没有任何二进制帧/大对象类型（无 `Vec<u8>`/base64/blob 帧字段）。要传帧必须改协议，而 JSON 文本协议对二进制天然不友好（base64 膨胀 ~33% + 每帧 JSON 序列化/反序列化 + 每帧长度前缀分帧）。

结论：视频继续走既有 TCP 路径，IPC 保持纯 JSON 控制/状态面；不引入共享内存/D3D 共享/独立数据通道（与 D7 一致）。

### 3.4 缓冲区所有权与释放（代码审查）

- **帧所有权链**：采集/编码后端（ffmpeg 子进程 stdout 或 `DroidCapture.exe` sidecar）→ `dx-media` Annex-B 解析产出 `AccessUnit`，`MediaCapture` 以有界队列交给调用方 → `dx-session` 的 `dx-session-pump` 线程（`rust/dx-session/src/session.rs` `spawn_pump`）调用 `capture.get_units(PUMP_POLL)` 得到 `Vec<AccessUnit>` → `StreamServer::put(&units)`（`rust/dx-session/src/server.rs`）在当前连接上同步写入（每帧校验 `1..=max_unit` 载荷长度；非阻塞 `send` + `send_wait` 时间片 + `send_stall` 预算）→ 返回 `PutOutcome { sent, dropped_connection }` 后 `units` 由 pump 线程释放（drop）。
- **帧从不在 UI 进程出现**：不跨进程共享所有权，也不进入 `dx-ipc` 的编码器。UI 侧只拿到 JSON 快照里的统计数字（`capture_fps`/`send_mbps` 等，见 §4.2 真实快照 3138 B）。
- **慢客户端 / 断开**：`put` 在 `send_stall` 超时或写失败时丢弃该连接并返回 `dropped_connection=true`（不阻塞 pump）；无连接时 `put` 是空操作，不缓存帧（不留历史帧占内存）。
- **采集侧**：`dx-media` 有界队列在采集后端停止/崩溃时由 `MediaCapture::stop()` 释放；采集后端是独立子进程，随会话停止/Engine 退出按既有逻辑终止（阶段 5 未改此路径）。
- **无共享内存/句柄**：本阶段结论不引入任何共享内存、D3D 共享纹理或额外通道，因此没有跨进程缓冲区的所有权/释放问题。

### 3.5 Engine 崩溃或 UI 关闭时资源回收

- **UI 正常关闭**（阶段 5 已实现）：`EngineLink` 发 `ui_shutdown { reason: quit|power_off }` → Engine `begin_shutdown`：Draining（拒绝新任务）→ 任务表 `drain(grace)` → `cancel_all()` → Stopping → Stopped → `core.request_shutdown()`；会话/采集/`StreamServer` 由 Engine 内的 `GuiBackend::shutdown` 走既有停止路径释放。Engine 若在 30 s 宽限内没有 UI 连接（例如 UI 被强杀）则自行进入同一关闭流程（D5）。
- **Engine 崩溃**：视频侧 TCP 连接断开、采集后端子进程随会话停止/父进程消失由 OS 回收；`adb reverse` 隧道由 `keep_link` 在下一次会话拉起时恢复（既有逻辑）。UI 侧 `EngineLink` 检测断连 → `Reconnecting`（退避重连、必要时拉起新 Engine）→ 重连后重新 `hello/ui_boot/ui_snapshot` 拿全量快照。管道句柄由 OS 在进程退出时关闭；本阶段未新增资源回收代码。
- **不引入 Job Object 的 `KILL_ON_JOB_CLOSE`**（D7/阶段 7 约束），避免误杀其他 DroidExtend 组件或用户进程。
- 两端均无需清理共享内存/共享纹理（因为没有）。

## 4. 约 10 Hz 状态/指标频率的 IPC 性能实测

### 4.1 方法与环境

- 环境（`docs/bench/stage26/env.json`）：Windows 11 家庭版 10.0.26100（64 位），AMD Ryzen 9 8940HX（16 核 / 32 线程，2401 MHz），15.2 GB 内存，rustc/cargo 1.100.1，git `main` @ `324cddf`（阶段 5 提交），**dev（debug）profile**，`--offline`。2026-12-24 16:19 +08 采集。
- 基准 1 —— 传输层：`rust/dx-ipc/tests/metrics_bench.rs`（`#[ignore]`，手动运行）
  - 真实命名管道（`IpcServer::bind` + `IpcClient::connect`）+ 真实 `dx-engine-protocol` 信封（请求、响应、事件均走完整分帧与协议校验）。
  - 服务端线程每 100 ms 发一条 `Event::Metrics`（`SessionStats`，285 B 信封）；客户端以 10 Hz 发 `Request::UiSnapshot`（应答载荷 3050 B → 信封 3091 B，按真实 UI 快照 3138 B 取值）。
  - 三个阶段各 10 s：A 仅事件、B 仅请求、C 混合（每 100 ms 先请求再收事件）。客户端与服务端在**同一进程**的两个线程（真实管道往返，不含 WebView2、不含 UI 线程）。
  - 命令：`DX_BENCH_SECS=10 DX_BENCH_REPLY_BYTES=3050 cargo test --offline -p dx-ipc --test metrics_bench -- --ignored --nocapture`
- 基准 2 —— 真实引擎：`rust/dx-engine/tests/ipc_traffic_bench.rs`（`#[ignore]`，手动运行）
  - 真实 `Engine` + headless `GuiBackend` + 真实 `EngineServer` + `IpcClient`（与 UI 的 `remote.rs` worker 走同一协议路径）。
  - `UiBoot` 一次（页面加载）；`UiSnapshot` 以 10 Hz（5 s）及 UI 实际节奏 300 ms（10 次）；`EngineStatus` 以 10 Hz（5 s）。
  - 命令：`cargo test --offline -p dx-engine --test ipc_traffic_bench -- --ignored --nocapture`

### 4.2 结果

**表 1：传输层 10 Hz 基准（`docs/bench/stage26/ipc_metrics.json`，每阶段 10 s）**

| 阶段 / 指标 | 样本 | min (µs) | p50 (µs) | p90 (µs) | p99 (µs) | max (µs) | mean (µs) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| A `Event::Metrics` 10 Hz 单向延迟 | 100 | 145.5 | 232.3 | 346.4 | 498.8 | 517.3 | 248.8 |
| B `UiSnapshot` 10 Hz 往返 | 100 | 273.3 | 417.9 | 591.8 | 773.9 | 917.5 | 445.3 |
| C 混合：请求往返 | 100 | 204.3 | 353.9 | 498.1 | 638.8 | 914.1 | 370.9 |
| C 混合：事件延迟 | 101 | 135.0 | 246.2 | 355.7 | 449.2 | 454.6 | 253.9 |

- 载荷：`event_wire_bytes` = 285 B；`reply_wire_bytes` = 3091 B（`reply_frame_bytes` = 3082 B）。
- 连接统计：`frames_in` 402 / `frames_out` 201；`bytes_in` 695,556 B（平均 1730 B/帧）；`bytes_out` 20,066 B（平均 99.8 B/帧）；`requests_sent` 201、`responses_matched` 201、`responses_unmatched` 0、`requests_timed_out` 0；`events_enqueued` 201、`events_coalesced` 0、`events_dropped` 0。
- 10 Hz 混合带宽估算：(3082 + 285) B × 10/s ≈ **33.7 KB/s ≈ 0.27 Mbit/s**。

**表 2：真实引擎 UI 流量（`docs/bench/stage26/engine_traffic.json`，10 Hz 阶段各 5 s，300 ms 节奏 10 次）**

| 测量 | 样本 | min (µs) | p50 (µs) | p90 (µs) | p99 (µs) | max (µs) | mean (µs) | 应答 JSON 大小 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `UiBoot` | 1 | — | — | — | — | 151.8 | 151.8 | 102 B |
| `UiSnapshot` @10 Hz | 50 | 933.1 | 1397.5 | 1732.5 | 2182.7 | 2182.7 | 1403.4 | 3138 B |
| `UiSnapshot` @300 ms（UI 实际节奏） | 10 | 1078.3 | 1290.0 | 1613.1 | 1628.2 | 1628.2 | 1359.0 | 3138 B |
| `EngineStatus` @10 Hz | 50 | 258.7 | 401.7 | 539.9 | 1043.0 | 1043.0 | 429.4 | 350 B |

- 连接统计：`frames_in` 113 / `frames_out` 113；`bytes_in` 217,800 B（平均 1927 B/帧）；`bytes_out` 11,450 B；`requests_sent` 113、`responses_matched` 113、`requests_timed_out` 0；`events_enqueued` 0、`events_dropped` 0；`max_frame_bytes` **3138 B**。
- UI 实际轮询周期是 300 ms（3.3 Hz，见 `dx-shell/src/remote.rs` 的 `SNAPSHOT_INTERVAL`）再加事件推送；阶段 6 要求的 ~10 Hz 量级由上面的 10 Hz 阶段覆盖，真实快照尺寸下往返仍在 ~2 ms 内，远小于 100 ms 周期。
- **说明**：以上均为 debug 构建、同进程/同机 headless 数据，应视为**上界**（release 构建未在本阶段测量，阶段 9 统一复测资源/性能）。

### 4.3 局限

- 基准 1、2 的客户端与服务端在同一进程（真实管道/协议信封，但不是两个独立进程）；未叠加 WebView2 渲染、GPU 抢占、磁盘/网络后台负载；未测 release 优化版本；每阶段仅一次运行（10 s / 5 s）。
- 只覆盖 `UiSnapshot` / `EngineStatus` / `Event::Metrics` 三类高频消息；`ui_logs`、公告、更新等低频路径未单独基准（它们的频率和体积都小于快照）。
- 未做系统级 CPU/RSS/延迟对比（属阶段 9）。

## 5. 无帧过 IPC 的证明

### 5.1 代码审查（静态依赖隔离 + 代码路径）

- `cargo tree --offline -p <crate> -e normal` 实测（阶段 5 提交 324cddf）：

| crate | 依赖 `dx-ipc` | 依赖 `dx-engine-protocol` | 依赖 `dx-engine` |
| --- | --- | --- | --- |
| `dx-session`（`StreamServer`、`spawn_pump`） | 否 | 否 | 否 |
| `dx-media`（采集、Annex-B、有界队列） | 否 | 否 | 否 |
| `dx-input`（触摸注入） | 否 | 否 | 否 |
| `dx-protocol`（PC↔Android 线协议） | 否 | 否 | 否 |

  `dx-session` 的正常依赖只有 `dx-protocol`、`dx-device`、`dx-display`、`dx-media`、`dx-input`、`dx-core`；`dx-media`、`dx-input` 只依赖 `dx-core`；`dx-protocol` 无业务依赖。**帧/输入相关 crate 无法调用 IPC 客户端或协议类型**。
- 帧发送路径（代码位置）：`rust/dx-session/src/session.rs:647-674` 的 `spawn_pump` 中 `capture.get_units(PUMP_POLL)` 产出 `units` 后直接 `server.put(&units)`；`rust/dx-session/src/server.rs` 的 `StreamServer::put` 在当前 TCP 连接上写 `<IQ>` 帧（`127.0.0.1:<port>`，默认 27183；`DXS3`/`DXS2` 握手）。该路径不含任何 `dx-ipc`/`dx-engine-protocol` 符号。
- 协议类型：`dx-engine-protocol` 只依赖 `serde`/`serde_json`；`Request`（39 项）、`ResponseData`、`Event`（11 项）中没有任何视频帧/二进制大对象字段；`Event::Metrics` 只是统计结构（`SessionStats`）。
- 进程边界：视频通路运行在 Engine 进程内（`dx-session` 随 `GuiBackend` 编排）；UI 进程只依赖 `dx-core` + `dx-shell` + `dx-ipc` + `dx-engine-protocol`，**代码上不存在帧进入 UI 进程的路径**；`ui_snapshot` 的真实应答 3138 B（表 2），只是 JSON 状态。

### 5.2 运行期证据

- **本次 IPC 基准的管道统计**（§4.2）：传输层基准 402 帧入 / 201 帧出，最大单帧 3082 B；真实引擎基准 113 帧入 / 113 帧出，最大单帧 3138 B，平均 1927 B/帧，**所有入帧均与请求一一对应**（`responses_matched == requests_sent`，`responses_unmatched = 0`，`events_enqueued = 0`）——没有一个帧是未被请求的视频帧或大对象；10 s 内总入站字节 695,556 B（约 68 KB/s），真实引擎 113 次往返共 217,800 B（约 218 KB），与「纯 JSON 状态/快照」一致。
- **视频侧的运行期证据（既有测试，本阶段复跑通过）**：
  - `dx-session/tests/server_loopback.rs`：用真实 loopback TCP 套接字驱动 `StreamServer`，`read_frame` 读取 `(stream_id, seq, payload)` 帧，验证握手与 `<IQ>` 帧只在 TCP 上收发。
  - `dx-engine/tests/stage3_cli.rs`：用合成的 Annex-B `replay_bytes()` 经 `session run --replay` 走完整「采集源 → `dx-session-pump` → `StreamServer::put` → TCP」路径（此路径无 IPC 参与）。
- 结论：**代码审查 + 依赖图 + 协议类型 + 基准管道统计 + 既有 TCP 回环测试**共同证明视频帧只走 TCP/`adb reverse`，不经过命名管道 IPC，也未被 UI 中转或复制。

## 6. 未改变的部分与偏差

- 未新增外部依赖：两个基准测试只用既有 `dx-ipc`、`dx-engine-protocol`、`dx-engine`、`dx-core`、`serde_json`；未改 `Cargo.toml` 依赖清单。
- 未改运行时代码、Wire 协议、前端、安装器；新增测试文件参与 `cargo test --offline --workspace` 编译，但因 `#[ignore]` 不执行（ignored 计数 4 → 6，套件 51 → 53，通过数不变 1658）。
- debug 数据是性能上界（§4.3）；基准 1/2 为同进程客户端/服务端，不是跨进程压测。
- 任务 v2 §8 的「IPC 在状态/指标频率（约 10 Hz 量级）下的性能数据」按状态/指标通道理解并实测；**未**把视频帧放进 IPC 做对比基准（禁止项 D7 + 协议不支持二进制帧），只在 §3.3 用带宽估算说明代价量级。
- 用户 m06129 曾要求「第五阶段做完先停下」，用户 m07748 说「继续」后进入本阶段；阶段 6 完成后按任务顺序停在此，不自动进入阶段 7。

## 7. 未来若加 UI 预览的评估门槛

只有在以下条件**全部**成立时，才值得引入共享内存 / D3D 共享 / 独立预览通道（即替代默认 D7 结论，走新 ADR）：

1. **明确的产品需求**：需要在主机 UI 内看到实时预览（不是「顺手看看」），且手机端链路仍需保留；
2. **IPC 方案实测不可接受**：把预览用的**已编码**帧放进 IPC 的基准显示代价不可接受（按 8 Mbit/s、60 fps 估算约 1 MB/s、60 条消息/s，是当前 10 Hz 状态流量 34 KB/s 的约 30 倍），且降频/合并快照无法满足需求；
3. **软件拷贝成为可见瓶颈**：在目标机器（含 4K/120 fps 或高动态场景）上，主机侧解码 + 呈现（走编码帧经本地套接字/复制）的实测帧率 < 30 fps 或额外端到端延迟 > 50 ms；
4. **有设计与评审**：缓冲区所有权/释放/崩溃回收、安全边界（仅同用户同会话可访问）、资源占用（CPU/GPU/RSS）目标与阶段 9 指标兼容，并通过评审；若采用共享内存/D3D 共享则按「新通道」重新走 ADR。

在此之前保持：视频只走 `StreamServer` → `adb reverse` → 手机；UI 只做控制与状态展示。若只是想低成本了解「画面是否在动」，现有 `UiSnapshot` 已包含 `capture_fps`/`send_mbps` 等统计（3138 B @10 Hz，成本可忽略），无需任何预览数据。

## 8. 交付清单与验证

- 基准测试（`#[ignore]`，手动运行）：
  - `rust/dx-ipc/tests/metrics_bench.rs`：真实命名管道 + 真实协议信封的 10 Hz `Event::Metrics` / `UiSnapshot` / 混合三阶段基准；
  - `rust/dx-engine/tests/ipc_traffic_bench.rs`：真实引擎（`Engine` + headless `GuiBackend` + `EngineServer`）的 `UiBoot` / `UiSnapshot`（10 Hz 与 300 ms 节奏）/ `EngineStatus`（10 Hz）基准。
- 原始数据：`docs/bench/stage26/ipc_metrics.json`、`docs/bench/stage26/engine_traffic.json`、`docs/bench/stage26/env.json`。
- 文档：`docs/STAGE26_VIDEO_CHANNEL.md`、`docs/STAGE26_VIDEO_CHANNEL.en.md`；`README.md` / `README.en.md` 进展句加入阶段 6 链接；`开发日志.md` §90 与 `CHANGELOG.en.md` §90 同步。
- 门禁（2026-12-24）：
  - `cargo fmt --all`（`cargo fmt`）通过；
  - `cargo clippy --offline -p dx-ipc -p dx-engine --tests` 无警告；
  - `cargo test --offline --workspace` → exit 0，**53 suites / 1658 passed / 0 failed / 6 ignored**；
  - `cargo run --offline -p xtask -- check` → **PASS（53 suites；1658 passed；0 failed；6 ignored）**。
- 验收对照：书面结论（§0、§3）、数据流架构图（§2）、性能数据（§4）、审查证明（§5）均已给出。

## 9. 留给阶段 7

- 阶段 7 在现有 `EngineLink` 之上扩展生命周期状态机（崩溃检测、重启退避、注销/关机/休眠处理、管道残留清理、PID/启动时间/版本/退出原因写入日志与诊断）；本阶段结论为其提供依据：IPC 仅承载 JSON 控制/状态流量，生命周期事件（`EngineState`/`TaskUpdate`/日志）与指标（`Event::Metrics`）都在同一状态面上，不涉及任何视频数据。
