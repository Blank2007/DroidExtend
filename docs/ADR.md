<p align="center">
  <b>简体中文</b> · <a href="ADR.en.md">English</a>
</p>

# DroidExtend Rust 重写架构决策记录（ADR-001 – ADR-018）

> **阶段 0 基线文档（2026-12-15）**。依据 [Rust迁移深度审计报告.md](Rust迁移深度审计报告.md) 的 §7.4、§7.5、§7.6、§9、§11，以及用户已接受的 §11 十四项推荐默认（下称“已接受默认”）撰写。本文只记录决策，不重复审计报告的证据链，也不新增实测结论；凡依赖真机或运行时的结论，均在“验证 / 回滚”中标注为阶段门禁。

## 范围、状态与编排说明

- **范围**：Windows 主机端核心的 Rust 迁移（10 个 crate + `xtask`），按路线 B 分阶段推进；目标版本从 `3.0.0-beta.1` 开始，阶段 0–10 各自独立验收、可回滚。保留与不重写清单见 ADR-009。
- **状态含义**：`已接受` 表示方向已由用户确认并在阶段 0 冻结；`阶段 0 接受` 表示在阶段 0 基线评审中接受，但含明确验证门或待定实施分支，须按“验证 / 回滚”复核，必要时以新 ADR 或修订记录变更。
- **与 §7.6 的对应**：ADR-001–ADR-011 与 §7.6 一一对应；§7.6 的 ADR-012（工具链）与 ADR-013（发布工具链固定与校验）按已接受范围合并为本文 ADR-012；本文 ADR-013 记录 §11 第 11 项预发布/更新语义、回滚与安装回执（与 ADR-008 配套）。§11 十四项默认的落点见文末对照表。
- **证据与边界**：文中引用的源码事实（如 `ROOT\DISPLAY\0001`、`_lastrun_done` 初始已置位、`ver_key` 缺陷）均来自审计报告 §6，证据等级不变；标注“待真机”“待运行时验证”的事项未在本文中宣称已验证。

## 决策一览

| ADR | 决策主题 | 状态 | 主要验证 / 复核阶段 |
|---|---|---|---|
| ADR-001 | 无线程运行时：OS 线程 + crossbeam/parking_lot | 已接受（阶段 1/2/3/5/6 复核实现） | 阶段 1、3、5、6、7 |
| ADR-002 | 保留 HTML/CSS/JS 前端与宿主桥接迁移 | 阶段 0 接受 | 阶段 0、7 |
| ADR-003 | DroidCapture.exe 冻结为 sidecar | 已接受（阶段 5 决策门结论：保留冻结 sidecar） | 阶段 5 决策门 |
| ADR-004 | 协议冻结与兼容认证 / 能力协商 | 已接受 | 阶段 0、3、6、8 |
| ADR-005 | 配置 schema v1、迁移、未知键与备份 | 阶段 0 接受（阶段 1 已实施；阶段 9/10 安装器落地卸载保留、升级备份恢复与旧自启清理；阶段 11 修复 MINOR-1 自启项归属保护） | 阶段 0、1、7、9、10、11 |
| ADR-006 | VDD 归属识别与显示操作后端 | 已接受 | 阶段 0、4 |
| ADR-007 | 关闭、退出、恢复状态机与 .dx-running 语义 | 阶段 0 接受（阶段 3 已实现会话部分） | 阶段 0、3、7 |
| ADR-008 | 更新签名与安装回执 | 阶段 0 接受（阶段 9/10 仍未实施，仍为 GAP） | 阶段 9、10 |
| ADR-009 | 最终移除 Python 与保留清单 | 已完成（阶段 11：构建/发版/测试全部迁入 `xtask`，Python 开发工具移除；阶段 10 已移除运行期 Python） | 阶段 8、9、10、11 |
| ADR-010 | 标题栏方案：先验证 hybrid，必要时全 HTML | 阶段 0 接受（阶段 7 定案原生 DWM 标题栏；阶段 10 资源迁入 rust/dx-shell/web、打包布局更新） | 阶段 0、7、10 |
| ADR-011 | 27184 触摸认证与最小提权 helper 评估 | 阶段 0 接受（阶段 6 已实施兼容认证；阶段 8 已实施 Android 客户端握手与滚动归一化；阶段 10 未实施最小提权 helper 评估） | 阶段 6、8、9、10 |
| ADR-012 | Rust 工具链、CI 与发布工具链固定校验 | 阶段 0 接受（阶段 1 已生效；阶段 2/3/4/5/6/7/8 沿用；阶段 9/10 扩展到构建与发布工具链校验；阶段 11 构建/发版/测试工具链原生 Rust 化、CI 去 Python） | 阶段 0、1、9、10、11 |
| ADR-013 | 预发布 / 更新语义、回滚与安装回执 | 阶段 0 接受（阶段 9 卸载保留数据与自启清理；阶段 10 3.0.0 切换并保留 2.4.9 回退；阶段 11 发布工具迁入 `xtask release` / `auto-release`；阶段 12 修复 2.4.x 应用内更新并发布 3.0.2；更新链与回执仍为 GAP） | 阶段 0、9、10、11、12 |
| ADR-014 | 2.4.x 应用内更新到 3.x：`/DIR` 盘符根容错与安装目录回退 | 已接受（阶段 12 已实施；两次真实 2.4.9 → 3.0.2 升级验证通过；3.0.2 已于 2026-12-19 21:52:35 +08 发布，release id `489128311`） | 阶段 12 |
| ADR-015 | 启动时一次 UAC 自提权、去 PowerShell/cmd 窗口与日志两档 | 已接受（阶段 13 已实施；3.1.0 已于 2026-12-20 发布） | 阶段 13 |
| ADR-016 | 补齐程序内更新链与三个设备诊断工具（3.2.0） | 已接受（阶段 14 已实施；3.2.0 于 2026-12-20 发布，release id 489853263） | 阶段 14 |
| ADR-017 | 窗口/托盘/文件图标、托盘后快捷方式激活与安装器目录说明（3.2.1） | 已接受（阶段 15 已实施；3.2.1 于 2026-12-20 发布，release id 490128562） | 阶段 15 |
| ADR-018 | 跨重启禁用虚拟屏节点的启用回退与完整错误信息 | 已接受（阶段 16 已实施；3.2.2 于 2026-12-21 发布，release id 490295141） | 阶段 16 |

## ADR-001 无线程运行时：OS 线程 + crossbeam/parking_lot

**状态**：已接受（阶段 0 冻结；阶段 1/2/3/5/6 复核实现）。

**背景**：主机端的工作负载是 Win32 消息循环与 WebView2 STA、阻塞式子进程与管道读写、adb 调用、本机 TCP 监听、COM 与托盘；同时只服务一台手机、至多一个视频客户端与一个触摸连接。审计显示现有问题集中在共享 socket 超时、启停无守卫、`Event` 竞态与清理超时（H2、H4、H8），而非缺少异步 I/O 框架。

**决策**：

- 不引入 Tokio 或其他异步运行时；线程间通信用有界 `crossbeam_channel`，小范围共享状态用 `parking_lot::Mutex`，帧数据以所有权移动或 `Arc<[u8]>` 传递。
- 线程按 §7.4 固定划分：UI 主线程（消息循环 + WebView2 STA + 托盘）、会话监督线程（状态机与编排）、流服务（accept、单活跃客户端、单写者发送、上行读取）、采集读取线程 + 有界队列（默认容量 6）、触摸读取与注入、更新下载、托盘消息窗口。
- 所有阻塞调用带超时或取消；禁止持锁期间调用 Win32、子进程或网络；同一 socket 只允许一个写者；UI 只读取会话线程生成的不可变快照。
- 停止与退出按阶段设置预算与日志，线程回收以 `join` 加超时兜底，不采用统一 30 秒截断（与 ADR-007 配套）。

**理由**：线程模型与 Win32/COM STA、阻塞子进程和 socket 的天然形态一致，迁移时可与旧 Python 线程结构逐项对照；依赖更少、行为可预测、死锁与竞态更易审查；单设备场景没有高并发连接需求，异步运行时的复杂度大于收益；真正要解决的是状态机串行化与资源所有权，Rust 类型系统已经足够。

**替代方案与否决原因**：

- **Tokio / 异步运行时**：需要把异步传播到 WebView2 COM、Win32 回调、子进程与 adb，阻塞部分还要 `spawn_blocking` 包装；桥接与取消语义复杂，且审计没有证据表明主机层并发是瓶颈。
- **仅用标准库线程与 `Mutex`/`Condvar`**：有界队列、超时选择与取消要自行实现，容易重演旧的共享锁与竞态问题。
- **通用线程池 / 任务队列**：会话状态机的唯一串行化点被拆散，命令顺序与停止语义难以审查。

**影响**：crate 依赖面小、线程数固定可观测、停顿阶段可逐段计入预算；代价是超时、取消、channel 关闭与 join 顺序需自行设计，并需在代码审查中重点检查锁内调用。

**验证 / 回滚**：阶段 1 用最小程序与 `clippy -D warnings` 验证；阶段 3/6/7 检查停止时延、超时注入、并发 Start/Stop、40 分钟稳定性与线程数。若个别模块确有异步收益，只能在该 crate 内部试验并单独提 ADR，不得扩散为全局运行时；任何阶段均可回退旧 Python 实现。

**阶段 1 实施记录（2026-12-15）**：未引入异步运行时或线程池；`dx-core` 仅使用标准库与 `serde`/`serde_json`，`dx-app` 为单线程 CLI 骨架，`cargo clippy --workspace --all-targets -- -D warnings` 通过。`crossbeam`/`parking_lot` 待阶段 3 线程与队列落地时按需引入，并继续遵守无线程运行时约束。

**阶段 2 实施记录（2026-12-16）**：`dx-device` 仍为同步阻塞模型：adb 与 PowerShell 子进程以独立捕获文件 + 轮询 + 超时/取消后 `taskkill /F /T` 回收（`process.rs`），APK 读取为纯同步 ZIP/AXML 解析；未引入 Tokio/线程池，也未新增 `crossbeam`/`parking_lot`。唯一新增外部依赖为 `miniz_oxide` 0.8.9（`default-features = false`、`features = ["with-alloc"]`，无 unsafe、无 C，仅 `dx-device` 使用，用于 DEFLATE 解压；D2-1）。结果见 `阶段2-ADB与Android设备管理.md` §2/§3。

**阶段 3 实施记录（2026-12-16）**：`dx-protocol` 为纯同步编解码/解析模型；`dx-session` 仍为 OS 线程 + `std::sync::mpsc::sync_channel` + `Mutex`/`Condvar` + 阻塞 `TcpListener`（每连接非阻塞 socket + 逻辑截止时间），未引入 Tokio/async、线程池、`crossbeam` 或 `parking_lot`，阶段 3 **未新增任何外部依赖**。`StreamServer` 单写者、独立读写截止时间与慢客户端隔离；会话监督线程串行处理命令并以 50 ms tick 驱动 pump/watchdog/stats；Replay 采集源为阶段 3 验证替身，真实采集留阶段 5。结果见 `阶段3-协议与会话.md` §2/§3。

**阶段 5 实施记录（2026-12-18）**：`dx-media` 仍为 OS 线程 + `std::sync::mpsc::sync_channel`（采集线程 → 有界队列，默认容量 6）+ `Mutex`/`Condvar` 背压，队列满时阻塞采集读取线程而非丢帧；`DroidCapture.exe` / ffmpeg 子进程各由独立线程读取 stdout/stderr，H-01 后 stdout reader 延迟到启动稳定窗结束（默认 1200 ms）再开始读帧；`dx-session` 在原有监督线程 + 50 ms tick 上串行接入采集源、发送观察者与 trace 写盘，仍无 Tokio/async 运行时、线程池、`crossbeam` 或 `parking_lot`，阶段 5 未新增任何外部依赖。采样口径变化：采集侧逐 AU 改用 host 单调 µs 时间戳（`t_stamp_us`）+ native 时钟对齐（`offset = min(t_stamp − t_out)`、`t_enc_done_est = min(t_out + offset, t_stamp)`、`t_enc_start_est = done − enc`），发送侧记录 `t_send_us` 与真实 wire 字节（帧头 12 B + payload），握手改为 µs；`wire_bytes` 文档口径由旧 4 B 修正为 12 B（H-05）。结果见 `阶段5-采集与媒体编排.md` §2/§3 与 `docs/evidence/stage5/`。

**阶段 6 实施记录（2026-12-19）**：`dx-input` 仍为 OS 线程 + `mpsc` 频道 + `Mutex`：监听线程 `accept_loop`（非阻塞 `TcpListener`，5 ms 轮询）；单一触摸 worker 线程通过 `mpsc::channel` 接收 `Command` 串行处理连接、手势状态与注入，同步查询（stats / release / accept 挑战）经每命令 `sync_channel(1)` 应答；每连接一个 `touch-reader-{conn_id}` 读线程（阻塞 socket + 写超时 1 s，EOF 时只释放本连接持有的状态）；看门狗线程按配置周期（默认 2 s）发 `WatchdogTick`，以 50 ms 唤醒片响应停止；`stop()` 幂等并 `join_bounded` 回收线程。`dx-session` 在原有监督线程 + 50 ms tick 上串行调用 `TouchServer` 启停、`set_touch`/`set_rect`/`set_device` 与 `release_input`。阶段 6 **未新增任何外部依赖**（`dx-input` 仅依赖 `dx-protocol` + `dx-core`；HMAC-SHA256 为 `auth.rs` 纯 Rust 无依赖实现），未引入 Tokio/async、线程池、`crossbeam` 或 `parking_lot`。结果见 `阶段6-输入与触摸.md` §2/§3、`docs/evidence/stage6/` 与 `tools/tmp/stage6-contract.md`。

## ADR-002 保留 HTML/CSS/JS 前端与宿主桥接迁移

**状态**：阶段 0 接受（阶段 0 冻结方向；阶段 7 前确认兼容 shim 或 Rust IPC）。

**背景**：`host/webui/web/` 的 HTML/CSS/JS 已完成 8 个设置页、托盘菜单、模态框、日志与更新界面，并通过 pywebview 的 `api`/事件/`evaluate_js` 与宿主交互，现有桥接有 26/28 个 act 契约。审计同时发现前端绑定、日志轮询、更新失败死路、条款 fail-open 等缺陷，以及桥接 `open_url`/`open_dir` 无白名单、页面无 CSP、标题栏命中代码漂移与 `WM_DPICHANGED` 缺失（M2、M7、H6）。

**决策**：

- 保留现有 HTML/CSS/JS 作为前端资产，不在迁移中重写 UI；`dx-shell` 以 WebView2 承载（`windows-rs` + `webview2-com`），前端随 exe 内嵌加载。
- 优先实现 pywebview 兼容 shim（`snapshot/logs/act/win/drag` 等白名单、类型化桥接），把前端改动限制在缺陷修复与必要适配；阶段 7 前用契约测试决定最终采用 shim 还是 Rust IPC，并把选择记录到实现说明或 ADR 修订。
- 桥接采用最小暴露面：动作白名单、参数校验、`open_url`/`open_dir` 白名单、CSP、`evaluate_js` 仅限静态字符串；补齐 26/28 个 act 契约测试。
- 前端只修复迁移阻塞缺陷（事件绑定、日志轮询、更新死路、条款 fail-open、模态框超时等），不改变视觉语言与页面结构。
- 支持范围为 Windows 10 2004 及以上 / Windows 11 x64 + 系统 WebView2 Runtime；缺失时明确提示并引导安装；不做 ARM64 与 Win7/8。

**理由**：阶段 7 是最高风险 UI 阶段，同时改前端与宿主会让回归无法归因；保留 HTML 能沿用已验收界面并与旧 UI 做截图对照；WebView2 已是现有运行时与安装包依赖；先把桥接契约固定，再决定 shim 或 Rust IPC，可避免过早锁定实现。

**替代方案与否决原因**：

- **改用 Tauri 或重写前端**：同时更换 UI 框架、视觉与宿主，回归面最大，且失去与旧界面逐页对照的基线。
- **继续长期使用 pywebview**：与最终移除 Python 的目标冲突，也无法修复 H2/H6 等宿主边界问题。
- **改用 Win32/MFC 原生界面**：重写成本高、观感变化大，偏离“HTML 原样复用”的范围约定。
- **直接改 Rust IPC 且不保留 shim**：前端需大改，26/28 个动作契约与事件时序都要重新验证，阶段 7 风险进一步放大。

**影响**：`dx-shell` 需实现 WebView2 COM STA 生命周期、窗口/DPI/托盘/单实例与桥接白名单；前端需清理既有缺陷并补契约测试；打包仍要求 WebView2 Runtime。旧 pywebview 路径保留到阶段 10，作为回退。

**验证 / 回滚**：阶段 7 做 26/28 act 契约测试与 8 页、模态框、日志、更新、条款、托盘、单实例、关闭、关机、DPI 跨屏的截图与交互回归，并与旧 UI 对照；任何回归都回退旧 pywebview 路径或旧 exe。阶段 0–6 不涉及前端替换。

## ADR-003 DroidCapture.exe 冻结为 sidecar

**状态**：已接受（用户已接受默认第 2 项；阶段 5 决策门已结论：保留冻结 sidecar）。

**背景**：`DroidCapture.exe` 是 C++17 + NVENC 的原生采集器，ffmpeg 为回退后端。审计确认其缺少 `nvEncodeAPI.h` 与构建脚本，当前无法从仓库复现构建；但它是现有低延迟链路的核心，且尚无隔离基准证明用 Rust 重做 DDA/NVENC 会带来收益。主机层真正可先改进的是编排、时间戳、背压与降级。

**决策**：

- 阶段 10 前把现有 `DroidCapture.exe` 作为冻结 sidecar 保留，Rust 不重写 NVENC/FFmpeg，也不直接持有 D3D 资源；发布包记录其哈希/版本并在构建时校验。
- `dx-media` 负责 `DroidCapture`/ffmpeg 的进程生命周期、参数拼装、Annex-B 与长度前缀读取、逐 AU 时间戳、有界队列（不超过 6）、显式背压、IDR 请求、崩溃重启与 ffmpeg 降级，以及 native `perf` 结构化输出。
- 定义 `CaptureBackend` trait 作为后端边界；Rust DDA/NVENC 采集器只作为阶段 5 之后的独立实验，是否替换由阶段 5 决策门的基准、稳定性与可复现构建证据决定，届时另立 ADR。
- 若后续补齐头文件、源码与可复现构建链，可重新评估解除冻结；在此之前不得把 sidecar 当可改源码维护。

**理由**：冻结 sidecar 避免把 GPU 生命周期、编码参数与不可复现构建同时纳入迁移风险；Rust 先做编排层可先兑现可观测性、背压与恢复收益；保留 ffmpeg 回退降低设备差异风险；符合已接受默认第 2 项。

**替代方案与否决原因**：

- **立即用 Rust 重写 DDA/NVENC**：缺可编译头文件与构建证据，无法区分迁移收益与环境/编码噪声，失败时也难以回退。
- **用 Rust 重写 FFmpeg 或替换编码器**：没有证据表明收益，且会丢失成熟回退路径。
- **继续由 Python 编排采集**：与最终移除 Python 的目标冲突，背压与时间戳问题也仍在。
- **把 sidecar 源码纳入日常修改**：当前不可复现构建，改动无法稳定验证。

**影响**：发布包继续携带 C++ sidecar 与 ffmpeg，需要哈希校验、崩溃监控与签名/完整性覆盖；采集上限仍由 sidecar 与编码器决定，主机层优化不能替代采集层基准；阶段 5 可能追加实验成本。

**验证 / 回滚**：阶段 5 对照 native/ffmpeg 的采集 FPS、新内容帧占比、编码耗时、GPU 占用、逐帧时间戳与延迟拆分，并测试崩溃与设备丢失恢复；sidecar 文件不动，`dx-media` 可回退旧采集编排或 ffmpeg；哈希不匹配时拒绝启动并给出明确错误。

**阶段 5 实施记录与决策门结论（2026-12-18）**：已实现 `dx-media` 采集编排（`CaptureBackend` trait；`DroidCapture.exe` 与 ffmpeg/`ddagrab`/`gdigrab` 子进程生命周期、Annex-B 与逐 AU 时间戳、容量 6 有界队列与背压、IDR 请求、崩溃/设备丢失恢复、native `perf` 结构化输出与 JSONL trace）并完成 bench 对照与真机验证；侧车文件未改，`DroidCapture.exe` 221,696 B SHA-256 `4febc77854bd6406e453a1ae11e3c15b55119a834a7e3f4d3beca97ad4ba95db`、ffmpeg 6.0（81,114,624 B）继续随发布包携带。**决策门结论：保留冻结的 `DroidCapture.exe` / ffmpeg sidecar，不投入 Rust DDA/NVENC 重写，也不新增 Rust 采集器实验（U2：无原型数据）。** 依据：① bench P3 on 臂（`old-native` vs `rust-native`，各 5 轮）无退化——capture FPS 120.00→120.01、编码 p50 2.254→2.268 ms、GPU/CPU/RSS 均在噪声内，说明编排层已把 Rust 路径带到与原生直连相同的下界，剩余成本在 sidecar 编码器本身；P3 nd 臂仅 `startup`/`first_frame` 1259.1 vs 272.1 ms 退化，Rust 1200 ms 启动稳定窗与旧 Python 的 1.2 s 等待同源，FPS/编码/GPU 均噪声内（n=5，MDE 与 Wilcoxon 见 bench README）。② H-07（关键帧 2 s 门控静默丢弃 `DXK1`）与 H-08（`snapshot` 2 s 超时误杀 `--capture auto`）均发生在会话/编排层并已修复、真机回归（run9、`session-auto`），与采集器实现无关；阶段 5 共关闭 H-01..H-05、H-07、H-08，均在编排/会话/CLI 层。③ 构建可复现：裁决依据审计 §6 的 sidecar 缺头文件/构建脚本现状未变，仍未补齐可复现构建链，把 DDA/NVENC 重写纳入迁移会同时引入 GPU 生命周期、编码参数与不可复现构建三重风险（见上文「替代方案」）。④ 真机与 bench 证据：`docs/evidence/stage5/{e2e/run4,deviceloss,keyframe-recovery/run9,fallback/,bench/}`；bench 独立步进成对统计 58 有效轮（bootstrap 10,000、MDE、Wilcoxon、A/A 专用 12 轮 within noise）。回退：`dx-media` 可回退 ffmpeg 或旧采集编排；`CaptureBackend` trait 保留将来独立实验边界，若后续补齐 sidecar 源码与可复现构建链，按本 ADR 重新评估解除冻结。

## ADR-004 协议冻结与兼容认证 / 能力协商

**状态**：已接受（阶段 0 冻结测试向量；认证与滚动统一在阶段 6/8 配套 Android 后启用）。

**背景**：跨端协议包括视频 `DXS3`、握手 `DXH1`/`DXP1`、上行 `DXU1`/`DXL1`/`DXK1` 与 9 字节触摸记录 `<BHHI>`；已发布 APK 与旧主机必须继续互通。触摸 9 字节格式自 1.6.0 起硬切换且无版本协商，滚动单位/归一化还涉及 Android 侧（M3、M15）；旧注释中的 `DXS1`、7 字节触摸等漂移会误导实现（M11）。

**决策**：

- 阶段 0 把视频、握手、上行、触摸 9 字节各 action、时钟偏差与 drift、异常/截断帧、迟到 hello 与旧 APK 场景固化为测试向量；`dx-protocol` 的解析与生成以向量为契约，向量随仓库维护。
- 保持旧格式默认行为不变；新增认证与能力协商只能作为向后兼容的扩展：旧 APK 仍可连接，或明确最低版本并在界面提示更新，不得静默断连。
- 能力协商使用显式版本/能力位，并与握手、认证配套；禁止在未同步 Android 的情况下单边修改 9 字节布局、滚动单位或手势语义。
- 滚动归一化、认证握手等确实需要的改动，经阶段 6/8 验证后与 Android 最小改动、双栈/兼容期一起发布；旧主机与新 APK、旧 APK 与新主机的组合按需纳入矩阵。
- 发送路径修复（单写者、独立超时、背压）属于实现层，不改变线上格式。

**理由**：协议是旧客户端能否继续工作的唯一契约；测试向量把“兼容”变成可执行回归；单边改动会直接破坏旧 APK，而能力协商为认证和字段扩展提供不破坏旧端的路径；同时为阶段 8 的 Android 最小改动划定边界。

**替代方案与否决原因**：

- **直接升级到新协议并强制更新 APK**：旧版用户会断连，离线设备无法升级，违背旧 APK 兼容窗口。
- **不冻结向量、只靠真机手测**：回归无法在 CI 中复现，格式漂移难以定位。
- **把认证塞进现有字段或复用保留位**：语义歧义，旧端可能误解析，风险高于显式协商。
- **在主机侧单方面统一滚动单位**：新旧 APK 的滚动手感与幅度会不一致，问题会被转移到手机端。

**影响**：`dx-protocol` 增加向量与兼容测试；协议演进需要双栈/协商代码；阶段 8 可能需 Android 最小改动与 APK 版本矩阵；H4 的发送路径问题不依赖协议变更即可修复。

**验证 / 回滚**：阶段 3 用旧/新实现同场景对照，并跑旧 APK + 新主机、断连/重连/迟到 hello、无采集断链、大帧/慢链路与 9 字节全 action/溢出场景；阶段 6/8 跑新旧 APK 矩阵。出现兼容失败时保留旧 `server`/`session` 与旧 APK，回退上一阶段或旧版主机。


## ADR-005 配置 schema v1、迁移、未知键与备份

**状态**：阶段 0 接受（阶段 0 冻结 44 键清单；阶段 1 已实现 schema v1、迁移、备份与单测，见下方实施记录；阶段 9 安装器落地卸载数据保留与自启清理；阶段 10 安装器落地升级时 `settings.json` 备份/恢复与旧自启清理重写；阶段 11 修复 `sync_autostart` 外来条目归属保护，关闭阶段 10 verifier MINOR-1）。

**背景**：现有配置为 44 键 JSON，但存在 `bool("false")` 被当作 True、坏文件静默回默认并在下次保存时覆盖、白名单丢弃未知键、无 schema 与备份等问题（M5）；`theme`、`auto_extra` 未落盘，`spatial_aq`/`gop`/`monitor`/`auto_launch` 永不落盘（M1）。更严重的是旧布局迁移只挂在废弃的 Tk 入口，新入口从不调用，卸载又会删除含 `github.token` 的应用数据（H7）。

**决策**：

- 定义配置 schema v1（含 `schema_version`），保留现有 44 键的名称、类型、默认值、范围与落盘语义；补齐/恢复 `theme`、`auto_extra` 等缺失键；布尔与整数严格解析并做范围校验。
- 保存采用原子替换（临时文件 + 重命名），保存前写 `.bak`；迁移失败或文件损坏时保留原文件、记录明确日志并提示用户，不得静默覆盖。
- 未知键在读取时保留、保存时写回（或经显式迁移处理），保证升级/降级不丢键；`schema_version` 只用于决定迁移路径，不作为删除未知键的依据。
- 阶段 1 恢复旧数据迁移：`~/.droidextend`、`data_dir.txt` 指向的数据目录与旧 TEMP 清理；迁移前备份，失败保留旧文件；迁移结果写入启动日志与设置页提示。
- 数据保留策略与 ADR-013 一致：卸载默认保留设置与日志并明确弹窗，绝不删除 `github.token`；清理自启动任务与 HKCU Run；自定义 `update_dir` 提示手动清理。

**理由**：既要兼容现有用户与降级，又要终止静默损坏；原子写与 `.bak` 让配置可恢复；未知键保留避免升级/降级互相破坏；旧布局迁移是真实升级路径，不能再依赖废弃入口；卸载保留 token 与清理自启是 H7 的直接修复。

**替代方案与否决原因**：

- **全新 schema、不迁移旧配置**：旧用户丢设置与日志，升级体验不可接受。
- **继续白名单裁剪未知键**：降级或扩展配置会丢键，问题只能推迟暴露。
- **迁移后删除旧文件**：失败时无法回滚，保留旧文件成本很低。
- **坏文件静默重置**：用户不知情且会被下次保存覆盖，属于数据损坏。
- **卸载继续删除全部数据**：会删掉发布 token，且与“默认保留”的已接受默认冲突。

**影响**：`dx-core` 需 schema、备份、迁移与并发保存测试；`theme`/`auto_extra` 等键修复会改变既有行为；首次启动可能触发一次迁移与提示；设置页需展示校验错误；安装器/卸载器需配合数据保留与自启清理。

**验证 / 回滚**：阶段 1 用 44 键 fixture 做往返、坏值、损坏文件、未知键、空文件与并发保存测试；演练旧布局升级、迁移失败回退、`.bak` 恢复；卸载后核对 token 未删、自启已清。回滚依赖原文件与 `.bak`；旧 Python 主机忽略额外 `schema_version` 仍可读取，迁移失败时走只读/默认配置并提供恢复说明。

**阶段 1 实施记录（2026-12-15）**：`dx-core::settings` 已实现 schema v1（44 冻结键 + `schema_version` + `theme` + `auto_extra` = 47 已知键，未知键经 `extra` 原样保留）、v1 严格解析 / legacy 容错迁移、`pointer_default` 迁移矩阵、高阶 schema 只读拒写、损坏隔离 `settings.json.corrupt-<时间戳>` 与 `.bak` 恢复/拒绝、保存前写 `.bak`、原子替换与进程内按路径互斥锁；`dx-core::paths` 实现数据目录解析、旧 `data_dir.txt` 迁移（失败保留指针）与旧 TEMP 清理；`dx-app` 提供可运行 CLI。真实 2.4.9 用户配置迁移后，旧 Python 主机仍可读出全部 44 键且值无差异（见 `阶段1-工作区与应用骨架.md` §3）。未含跨进程保存锁与 mtime 冲突检测、设置页恢复提示、卸载数据保留与自启清理：分别留待阶段 7（单实例与设置页）与阶段 9/10（安装卸载链），已在阶段 1 报告 §4 披露。

**阶段 9 实施记录（2026-12-19）**：安装器 `tools/installer/DroidExtend.iss` 落地卸载默认保留用户数据与自启清理（阶段 1 留待阶段 9/10 的安装卸载链）：`[UninstallDelete]` 仅清 `_runtime`、`tmp`、`tools\tmp`，默认卸载保留设置、日志、updates、诊断、cursor-profile、`data_dir.txt` 与 `%LOCALAPPDATA%\DroidExtend`，移除旧 `{app}\*` 兜底；`[Code] RemoveAutostartEntries()`（HKCU Run `DroidExtend` + 计划任务 `DroidExtend`）仅在卸载 `usUninstall` 执行，升级 `PrepareToInstall` 只 `taskkill`、不清自启；`/DELETEUSERDATA` 才在 `usPostUninstall` 删除用户数据且绝不删 `github.token`、绝不动 `%USERPROFILE%\.config\droidextend` 与 `%DROIDEXTEND_HOME%`；`ConfirmUninstall` 文案中英同步；`tests/test_stage9_packaging.py` `IssUninstallPolicy` 6 tests 覆盖。真实 UAC 卸载运行时（保留与 `/DELETEUSERDATA`）未验证（UNVERIFIED）；OBS-1：`/DELETEUSERDATA` 的 `{app}\*` 通配可能删除用户手工放入 `{app}` 的 `github.token` 等文件。详见 `docs/阶段9-构建与升级链.md` 与 `docs/evidence/stage9/`。

**阶段 10 实施记录（2026-12-19）**：在阶段 9 卸载策略基础上完成升级链的数据保留与自启迁移，并修复 verifier MAJOR-1。**真实机制**：Inno Setup 升级安装时不会运行旧卸载器；默认 `UninstallLogMode=append` 会把新记录追加进旧 `unins000.dat`，2.4.9 卸载日志中的 `[UninstallDelete]` 兜底删除（`{app}\*`、`{app}\settings.json`、`{localappdata}\DroidExtend`）会在升级后卸载时误删用户数据。修复：`tools/installer/DroidExtend.iss` 设 `UninstallLogMode=overwrite`（新安装器以自己的记录覆盖旧 `unins000.dat`，不留孤儿日志），并新增 `[InstallDelete]` 清除 2.4.9 遗留的 `{app}\_internal`（Python 运行时）与 `{app}\_runtime`（WebView2/CLR 缓存）。`PrepareToInstall` 先 `taskkill /F /IM DroidExtend.exe /T`，并把 `{app}\settings.json` 复制到 `{tmp}\DroidExtend-settings-backup.json`（`SettingsBackupPath` / `SettingsBackupAvailable`）——该备份仅作防御性措施；`CurStepChanged(ssPostInstall)` 在备份可用且新版尚未生成 `settings.json` 时恢复；安装完成后执行 `RemoveAutostartEntries()` 清理旧的自启项（计划任务 `DroidExtend` 与 HKCU Run `DroidExtend`），随后由 `dx-app` 的 `sync_autostart` 以新命令 `"{exe}" gui` 重写；`dx-app` 的 `cli/gui.rs` 新增 `autostart_command` / `autostart_output_has_gui` / `autostart_needs_rewrite`，即使 `want` 未变，发现旧命令缺 `gui` 也会重写自启。`[Icons]`/`[Run]` 增加 `Parameters: "gui"`；卸载仍沿用阶段 9 默认保留用户数据与 `/DELETEUSERDATA` 语义（未改）。fixture 实测（`docs/evidence/stage10/upgrade-fixture/`，Inno Setup 6.7.3；`old.iss`/`new.iss`/`ctrl.iss` + `run_fixture.py`，2026-12-19 07:12）：`with_overwrite` 升级后卸载保留 `settings.json`、`DroidExtend.log`、`data_dir.txt`，`without_overwrite` 复现误删，`_internal` 升级后即被移除。真实 UAC 升级/卸载运行时未验证（UNVERIFIED，见阶段 10 报告）。

**阶段 11 实施记录（2026-12-19）**：修复阶段 10 verifier MINOR-1——`sync_autostart` 在隔离 `--data-dir` 或便携副本且 `autostart=false` 时可能清掉本机已安装副本的全局自启项。`rust/dx-app/src/cli/gui.rs`（+746/-53）把自启同步改为 `sync_autostart(&mut self, reason: AutostartSyncReason)`，`reason` 取 `Startup` / `UserAutostartOn` / `UserAutostartOff` / `SettingChanged`；新增 `AutostartEntryState{Absent,Owned,Foreign}` 与 `AutostartAction{Noop,KeepForeign,Write{clear_run},Delete{task,run,foreign_kept}}`。`Foreign` 指自启命令指向不同的 exe：启动或设置变更且 `autostart=false` 时保留外来条目并记录日志 `检测到其它副本的开机自动启动项（<command>），已保留未改动。`；只有用户显式开启（false→true）才强制写入当前 exe（`schtasks /Create ... /RL HIGHEST`，失败回退 `reg add`，仅清理 Owned 的 Run 值）；显式关闭只删除 Owned 并保留 Foreign；旧 2.4.9 的 Python 宿主命令（`python`/`pythonw`/`py`/`cmd`/`wscript`/`cscript`/`powershell`/`pwsh`/`mshta`）仅当脚本路径位于当前安装目录内才视为 Owned。新增 7 个自启单测（自启相关共 9 个）；真窗/注册表 e2e 复验见阶段 11 报告与 `docs/evidence/stage11/minor1/`。**真机复验（2026-12-19，`real11_full.py --phase minor1`，22/22 PASS）**：非提权环境下 `schtasks /Create /SC ONLOGON /RL HIGHEST` 返回 `Access is denied`（`/SC ONCE` 可成功；2.4.9 同样先 schtasks 后回退；3.0.x dx-app 为 asInvoker、无 UAC manifest），因此显式开启时先尝试计划任务，失败回退写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 自己的值并记录日志 `已设置开机自动启动：…`，显式关闭时删除；外来项按上述规则保留并记录日志（`autostart=true` 启动且存在外来项时追加 `本次未写入本副本的开机自动启动项。`）。

## ADR-006 VDD 归属识别与显示操作后端

**状态**：已接受（阶段 0 冻结归属契约；阶段 4 真机验证后端）。

**背景**：`--fix-display`、关机 fast 清理与启动自愈曾硬编码 `ROOT\DISPLAY\0001`；`MttVDD.inf` 只声明 `Root\MttVDD`，实例序号并不固定，第三方虚拟屏（MuMu、Parsec、GameViewer 等）可能占据 0001，导致禁错设备或漏禁自家设备（H1）。此外 `is_our_display` 与 `find_vdd_adapter` 的判据不一致，`vdd_install.ps1` 按 `*Virtual Display*` 判断成功可能假阳性，模式表有 90 组上限，关机 fast 路径只有约 2 秒预算（M6、M12）。

**决策**：

- 归属识别只按 PnP 的 HardwareIds 与 monitor id（结合适配器/显示器匹配），禁止使用 `ROOT\DISPLAY\0001` 或任何固定实例号；自愈、fast 清理、`cleanup_orphans` 与 `--fix-display` 共用同一归属谓词。
- 保留 `MttVDD` 驱动与 `C:\VirtualDisplayDriver` 资产不重写；`dx-display` 通过 `DisplayBackend`/`VddProvisioner` 抽象调用显示与驱动操作，阶段 4 先沿用现有脚本/nefcon 后端，是否改为直接 Win32/SetupAPI 由真机验证后记录修订。
- 禁用/卸载前校验节点存在且归属匹配；脚本成功判定改为按归属/ID 与退出码，不再用 `*Virtual Display*` 模糊匹配；模式表不超过 90 组，不破坏现有拓扑与自定义模式。
- 关机 fast 路径在 2 秒预算内只做必要释放（显示/节点），允许不清 adb；`--fix-display` 走轻量二进制，不链接 WebView2/CLR。
- UAC 取消、无管理员权限、缺文件、节点残留等情况给出明确错误与可回退路径。

**理由**：按实例号硬编码是与语言无关的真实机器正确性问题，必须作为不可妥协的契约；脚本后端保留现有经验、降低阶段 4 重写风险，真机数据再决定是否原生实现；不重写驱动是风险/收益比最高的选择；统一归属谓词可同时修复自愈与清理的误判。

**替代方案与否决原因**：

- **继续使用 `ROOT\DISPLAY\0001`**：在装有第三方虚拟屏的机器上会禁错设备或漏禁 MttVDD，正是 H1 缺陷。
- **阶段 4 直接全量重写为 Win32/SetupAPI**：多显卡、多虚拟屏与 UAC 场景尚未验证，失败时缺少脚本回退。
- **用适配器描述模糊匹配**：`*Virtual Display*` 等描述不能唯一标识 MttVDD，第三方虚拟屏同样命中。
- **重写 MttVDD 驱动**：超出迁移必要范围，驱动稳定性风险远高于收益。

**影响**：`dx-display`、自愈与 `--fix-display` 的统一归属层需要新枚举逻辑；fast 路径要控制 PnP 枚举开销；阶段 4 需准备含第三方虚拟屏的测试机；模式表与关机预算成为硬约束。

**验证 / 回滚**：阶段 4 在至少含 2 个第三方虚拟屏的机器上证明只操作 MttVDD；覆盖 UAC 取消、无管理员、缺文件、节点残留、extend/mirror/retarget/stop/detach/自愈/`--fix-display`、模式/刷新率/位置校验；脚本假阳性与禁用失败要有明确失败路径。旧 `vdd.py`、`win_display.py` 与脚本保留，可随时切回；驱动不卸载。

**阶段 4 实施记录（2026-12-18）**：`dx-display` 落地统一归属层与显示控制：HardwareIds 只接受整值 `Root\MttVDD`（大小写不敏感）、monitor id 只接受 `mtt1337`/`mttvdd` 分隔 token；本机 `scan` 在 29 个显示适配器（20 个第三方虚拟屏：10 GameViewer + 10 MuMu）下判定准确，`retarget`/`attach`/`detach` 之前强制归属 gate——物理 `\.\DISPLAY1`、GameViewer `\.\DISPLAY10` 与不存在设备均被拒绝（退出码 1、桌面不变）。真机发现并修复 `SetDisplayConfig` FFI 参数顺序写反导致的 `0xC0000005` 崩溃（`extend`/`validate` 因传 0/null 侥幸可用，真实 detach 才暴露）；`attach` 在 `ChangeDisplaySettingsEx` 返回 `DISP_CHANGE_FAILED (-1)` 时改用扩展拓扑兜底并校验请求模式（旧 Python 同样 rc=-1）；`reload_modes` 校验重启操作成功并等待新实例名（DISPLAY37→DISPLAY38），失败返回 ok=false。`vdd_install.ps1` 与 `vdd_install_cmd.bat` 改用整值 `Root\MttVDD` 与 PnP 节点/注册表双证据，脚本合成夹具覆盖假阳性、UAC 取消、缺文件、节点残留；脚本后端保留。真实安装/卸载与真实 UAC 取消未执行（GAP-01/02）；详见 `docs/阶段4-显示控制.md` §4 与 `docs/evidence/stage4/verifier-report.md`（独立验证 PASS，无未关闭 BLOCKER/MAJOR）。

## ADR-007 关闭、退出、恢复状态机与 .dx-running 语义

**状态**：阶段 0 接受（阶段 0 冻结语义；阶段 3 已实现会话状态机/监督线程/StreamServer 停止与清理，阶段 7 验收完整关闭/退出）。

**背景**：启停没有 busy 守卫，旧 server/pump 可能存活；`_lastrun_done` 初始已置位使 20 秒等待失效；自愈与“开始”存在隐式竞态；退出只 `join(30)` 会截断清理；关闭异常分支不真正退出；更新前 `skip_vdd_off` 被关机兜底绕过（H2）。此外断链恢复依赖写失败或新 accept，`capture=None` 时 `_tick` 不运行，无人值守的 APK 更新询问可达 300 秒（H8）。`.dx-running` 标记用于崩溃后自愈，现有语义必须重新定义清楚。

**决策**：

- `dx-session` 建立显式状态机（Idle/Starting/Streaming/Stopping/…），命令经有界 channel 交给会话监督线程串行处理；并发或重复 Start/Stop 幂等拒绝；自愈完成前不得并发启动“开始”。
- `.dx-running` 在显示变更前写入（至少含 PID、时间与归属信息），正常清理后删除；启动自愈只清理归属匹配（ADR-006）的遗留显示/节点，且用显式事件/Future 而非已置位的 `Event`。
- 停止顺序固定为：停止接受新连接 → 停止采集并回收子进程 → 关闭手机连接 → 释放触摸按键 → 停止触摸服务 → 按策略 detach 显示 → 按档位关 VDD → 清理 reverse/adb → 删除 `.dx-running`。
- 退出时 UI 先隐藏，再按阶段执行清理并记录预算与耗时，最后销毁 WebView；禁止用 30 秒统一截断；关机 hook 走 fast 路径（2 秒内释放显示/节点，允许不清 adb）；关闭、询问、重置、更新与条款等异常分支都必须保证最终退出。
- 更新前跳过 VDD 的策略必须被关闭流程尊重，兜底逻辑不得绕过 `skip_vdd_off`；断链恢复与 APK 更新询问要有明确超时与默认结果，无人值守不得阻塞 300 秒。

**理由**：H2/H8 的根因是隐式标志与竞态，显式状态机把启停、更新、关机和自愈收敛到单一串行化点；`.dx-running` 是崩溃恢复唯一可信标记，写入/删除时机必须确定；阶段 7 需要可重复的关闭验收；关机 2 秒与“关闭异常必须能退出”是系统级硬约束。

**替代方案与否决原因**：

- **继续用多个 Event/布尔标志**：竞态难以穷举与审查，H2 的问题会以新的形式重现。
- **清理无限等待**：关机/退出会被拖死；统一 30 秒截断又会丢清理。
- **直接强杀进程**：会留下显示、驱动节点、reverse 或触摸按键状态。
- **只靠异常兜底**：无法保证异常分支退出，也无法给出可观测的失败阶段。

**影响**：`dx-session` 成为唯一编排层；`dx-shell`/`dx-app`、更新、托盘与单实例都要接入同一状态机；需要为每个阶段设置预算并保留错误链；`.dx-running` 的字段与清理逻辑需旧/新版本兼容。

**验证 / 回滚**：阶段 7 覆盖正常关闭、异常分支、托盘隐藏、单实例、关机 fast 路径、更新跳过 VDD、并发 Start/Stop 与自愈；检查清理顺序、预算、日志与无残留进程/节点。失败时回退旧 pywebview 路径或旧版主机；`.dx-running` 清理逻辑保持旧/新通用（§9.3）。

**阶段 3 实施记录（2026-12-16）**：`dx-session` 已建立显式 `SessionState`（Idle/Starting/Listening/Streaming/RecoveringCapture/Stopping/Stopped/Failed）与 `SessionHandle` 监督线程，命令经有界 channel 串行处理，`start`/`stop`/`shutdown` 幂等；pump 以 400 ms `get_units` 驱动 `StreamServer`，stop 顺序覆盖停止接受新连接 → 停采集 → 关手机连接 → 清统计/停止监督，并记录 `stop_ms`（实测 7 ms）。`.dx-running`、显示/触摸/VDD 清理、托盘/单实例/关机 fast 路径与完整退出预算留阶段 4/6/7；阶段 3 不删除旧 `host/session.py`。结果见 `阶段3-协议与会话.md` §2.4/§3。

**阶段 4 实施记录（2026-12-18）**：`.dx-running` 由 `selfheal.rs` 在显示变更前写入，内容为 `pid {pid} {UTC 时间} app=DroidExtend hwid=Root\MttVDD root="{根目录}"`；正常清理后删除。启动自愈只在标记存在且归属匹配时清理残留虚拟屏，并在收拾后复核节点确实禁用；写标记失败或清理不彻底返回 `ok=false`（CLI 退出码 1、JSON `ok:false`），不再假成功；`power-off` 在标记删除失败时同样 `ok=false`（真机 `.dx-running` 为目录时验证）。`--fix-display` 作为独立轻量入口接入（`--no-box`/`--json`），只接受本程序归属设备。完整关闭/退出顺序、托盘、单实例与 fast 路径预算仍由阶段 7 验收；`docs/evidence/stage4/real2-selfheal-*.json` 与 `real2-poweroff-*.json` 记录了真机成功/失败路径。

**阶段 7 实施记录（2026-12-19）**：`dx-shell`（tao 0.38 + wry 0.58）落地原生窗口与关闭状态机：`close.rs` 管理 askClose 的退出 / 收进托盘 / 取消 / 记住选择与默认动作（`CloseAction{Quit,Tray,Ask}` 来自设置），超时 15 s 自动收进托盘；`tray.rs` 手写 `Shell_NotifyIconW`（显示/退出菜单与气泡通知）；`single.rs` 命名互斥 + 消息激活已有窗口（第二实例 exit 0 且实例 1 窗口恢复前台）；`winhook.rs` 的 `WM_QUERYENDSESSION`/`WM_ENDSESSION` 会话钩子走 `ShutdownReason::PowerOff` 快速路径（真机仅钩子注入验证，真实系统关机 UNVERIFIED）；托盘隐藏 `UiEvent::HiddenToTray` 调 `release_input()` → `release_touch("控制窗口已关闭")`（阶段 6 GAP-1 关闭，`TouchServer::release` 仅在持有按压时有日志，OBS-1）；`dx-app gui` 退出清理停会话、清 adb、落日志。真窗 W2（关闭/askClose/单实例/15 s 超时）与 W6（干净退出）PASS；修复 B1（取消后状态机未复位）、B3（tao `WaitUntil` 空闲不唤醒 → `EventLoopBuilder::with_user_event` + 50 ms Wake 线程）、B4（`RefCell` 重入 panic）、B5（ask 超时双隐藏）、B6（winhook `WM_DESTROY` 未 `PostQuitMessage`）。`dx-app gui` 为 opt-in，默认宿主仍为旧 pywebview；独立验证员报告待出。结果见 `docs/evidence/stage7/gui/report.json` 与 `docs/evidence/stage7/implementation.md`。

## ADR-008 更新签名与安装回执

**状态**：阶段 0 接受（阶段 9 仅完成构建/工具链基础；阶段 9/10 未实施内嵌签名、安装回执与 `dx-update` 更新链，仍为 GAP；证书可用性决定是否叠加 Authenticode）。

**背景**：现状只校验来源同为 GitHub 渠道的 SHA-256，`signature_status` 仅作信息展示、未参与安装；安装结果只在日志里，失败仍重启旧版，180 秒超时后仍继续安装；`update_dir` 可由用户配置又以 `-ExecutionPolicy Bypass` 启动脚本；当前 exe 与安装包均为 `NotSigned`（H3）。旧 2.4.9 客户端没有验签能力，只能靠 SHA-256 + HTTPS 过渡，且 README 的“两处校验”描述与实现不一致。

**决策**：

- 阶段 9 新客户端内嵌公钥，对安装包 `DroidExtend-Setup-<ver>.exe` 与发布元数据做 detached 签名（Ed25519/minisign）；安装前必须验签与摘要校验，失败即拒绝执行并给出可操作提示。
- Authenticode 作为可选叠加：有代码签名证书时对 exe 与安装包签名并校验；没有证书时至少完成 detached 签名；README、通知与校验表必须如实描述实际校验路径，不再宣称未实现的双重校验。
- 安装回执：安装器写入结构化结果（版本、成功/失败/取消、阶段、退出码、时间、校验结果），新客户端读取并展示；失败或取消不静默重启、不自动删除安装包，提供重试、回滚到旧版或手动下载路径。
- 下载与应用流程可取消、有进度事件；修正 180 秒超时语义；`update_dir` 与脚本执行策略最小化风险，不把可执行脚本写进用户可配置目录后绕过策略执行。
- 兼容过渡：保留 `DroidExtend-Setup-<ver>.exe` 资产名、`/releases/latest` 响应与正文校验表格式；旧客户端仍按 SHA-256 + HTTPS 更新，新客户端兼容旧 `check()`/`pick_asset()` 行为。

**理由**：无签名时同渠道 SHA-256 不能证明来源，`signature_status` 形同虚设；内嵌公钥的 detached 签名不依赖证书采购即可落地，证书到位后叠加 Authenticode 形成双层信任；安装回执把“失败仍重启”的静默失败变为可观测、可重试、可回滚；兼容过渡避免旧客户端被更新链切断。

**替代方案与否决原因**：

- **只保留 SHA-256 + HTTPS**：发布渠道或元数据被篡改时校验同时失效，无法满足更新完整性要求。
- **强制要求 Authenticode 并等待证书**：会阻塞阶段 9，用户不一定购买证书。
- **只做签名不做回执**：安装失败仍不可观测，用户无法判断旧版是否被替换。
- **只签发布元数据不签安装包**：安装包可被替换，信任链不完整。
- **保留 180 秒后继续安装**：旧进程未退出就安装，容易产生半更新状态。

**影响**：发布流程需管理离线签名密钥与公钥轮换，`xtask` 需集成签名/验签/回执校验；安装器需写回执并处理失败/取消；旧客户端只能走兼容过渡；README 安全声明与发布说明需同步更新。

**验证 / 回滚**：在干净虚拟机覆盖更新成功、失败、取消、篡改、断网、旧 2.4.9 升级与回执读取；验证失败不重启旧版且可重试/重装；`release --dry-run` 无副作用。回滚保留旧安装包与旧 exe，可重装 2.4.9；签名密钥泄露时按预案轮换公钥并发布新客户端。

**阶段 9 实施记录（2026-12-19）**：本阶段**未实现**内嵌签名（Ed25519/minisign）、安装回执或 `dx-update` 更新链（`dx-update` 仍为脚手架、`update-receipt.json` 仅计划草案）；仅落地构建/校验基础（`xtask verify-version`/`hash`/`build-info`/`build`/`release --dry-run`、`tools/toolchain.lock.json`、`rust.yml` 版本/哈希步骤）与安装器卸载策略（`/DELETEUSERDATA`、确认文案、keystore 守卫）。ADR-008 的签名验签、安装回执、失败/取消/回滚端到端仍留阶段 10（见阶段 9 报告 §9，UNVERIFIED-4）。

**阶段 10 实施记录（2026-12-19）**：程序内更新链（`dx-update` 的版本检查/下载/内嵌签名验签/安装回执/取消与回滚）在本阶段**仍未实施**，ADR-008 的签名与安装回执要求仍为 GAP；3.0.0 正式版的 GUI 不含 `checkUpdate` / `installUpdate`（返回 `E_UNIMPLEMENTED`），更新方式为手动下载安装包覆盖安装。2.4.9 客户端的更新提示由其既有 Python 逻辑完成（本阶段未改动、未实测）。详见阶段 10 报告与开发日志 §74.4。

## ADR-009 最终移除 Python 与保留清单

**状态**：已完成（阶段 11：构建/发版/测试全部迁入 `xtask`，Python 开发工具移除；阶段 10 已把默认宿主切换为 Rust GUI、移除 Python 运行时与旧构建链）。

**背景**：用户已确认最终不保留 Python 运行时与 Python 开发工具；`release.py`、`android/build.py`、`provision2.py` 将由 Rust `xtask` 取代；同时 Android Java 客户端、MttVDD 驱动、FFmpeg/NVENC、Inno Setup、HTML/CSS/JS、PS/bat 驱动脚本与冻结的 `DroidCapture.exe` 继续保留。迁移期必须用旧 Python 主机作为行为 oracle 与回滚路径，且阶段 10 前不得删除旧实现（§8.1、§9.3）。

**决策**：

- Windows 主机端核心全部 Rust 化；阶段 10 验收通过后移除旧 `host/`、Python 开发工具与 PyInstaller 相关产物，`release.py`/`android/build.py`/`provision2.py` 由 `cargo xtask` 接管（阶段 11 已执行：构建/发版/测试全部迁入 `xtask`，仓库不再含 Python 开发工具）。
- 保留清单：Android Java 客户端、MttVDD 驱动与 `tools/vdd` 资产、FFmpeg/NVENC、`DroidCapture.exe` 冻结 sidecar、Inno Setup 安装器、HTML/CSS/JS 前端、PS/bat 驱动脚本与 `adb.exe`。
- 迁移期旧 Python 主机与工具保留且可运行，仅作 oracle 与回退；旧版只修阻塞基线与数据安全的极小改动，每项先汇报，其余在 Rust 对应阶段修复。
- 阶段 8 默认不改 Android Java；只有安全或协议验收认为必须时才做最小改动（认证握手/token、滚动归一化），并保持旧 APK 兼容；前台服务/常驻通知、`targetSdk` 升级单独立项，不混入本次迁移。
- 阶段 10 退出条件：功能矩阵、性能非劣（阶段 0 冻结阈值）、40 分钟稳定、旧版升级与回退演练、无 Python 依赖检查、用户验收；保留 2.4.9 安装包、旧分支与 tag；VDD 驱动不卸载。

**理由**：符合用户已确认目标与 AGENTS 的双语/文档规则；保留成熟原生组件可把风险集中在主机层；渐进替换让每阶段可对照、可回滚；Android 与驱动不重写可避免范围膨胀；旧 Python oracle 是兼容性验收的基准。

**替代方案与否决原因**：

- **长期保留 Python 运行时，只替换部分模块**：不满足最终目标，且长期维护双栈。
- **一次性删除 Python 与旧主机**：回滚等于放弃整版，回归无法归因，风险过高。
- **顺带重写 Android 客户端、驱动或编解码器**：高风险、低收益，明显超出范围。
- **阶段 8 顺手升级 targetSdk 或加前台服务**：引入与迁移无关的兼容风险，破坏旧 APK 兼容窗口。

**影响**：阶段 9/10 需把构建、发布、APK 打包与校验全部迁入 `xtask`；CI 与发布文档需重写；旧用户升级与数据迁移需演练；阶段 10 之后维护面显著缩小。

**验证 / 回滚**：每阶段打 tag，阶段 10 前旧版始终可发布/可回退；阶段 10 执行全功能矩阵、性能与非劣阈值对照、40 分钟稳定、旧 2.4.9 升级/回退、无 Python 依赖检查；失败回退阶段 9 或 `main`/2.4.9，旧安装包保留可重装。

**阶段 9 实施记录（2026-12-19）**：`xtask` 新增 5 个子命令（`verify-version`/`hash`/`build-info`/`build`/`release --dry-run`，零新依赖、可 `--offline`）；`xtask build` 非 dry-run 仍委托既有 Python 构建器（`tools/release.py`、`android/build.py`）与 ISCC，Rust 化构建入口与移除 Python 留阶段 10；`android/build.py` 删除 `keytool` 自动生成并加 keystore 守卫；`rust.yml` 新增版本/哈希与 Python 打包测试步骤。旧 `release.py`/`auto_release.py` 逻辑未改（beta.10 由 `auto_release` 执行）；Rust 化构建入口与 Python 移除仍按本 ADR 留阶段 10。

**阶段 10 实施记录（2026-12-19）**：ADR-009 **部分完成**。已完成：默认宿主切换为 Rust GUI（`DroidExtend.exe` 由 `dist\dx-app-<版本>.exe` 安装，`gui` 子命令显式/隐式，快捷方式与自启带 `gui`）；前端资源迁至 `rust/dx-shell/web` 并嵌入可执行文件；移除 Python 运行时与旧构建链——删除 `host/**`（仅保留 `host/version.py`）、根目录旧 `DroidExtend.exe` 与 `_internal`、`tools/pybuild`、`tools/bench/**`、24 个一次性 `tools/*.py`、12 个旧 host 测试与 `.github/workflows/ci.yml` 的 Python 步骤；`tools/release.py` 的 `build_exe` 改为 `cargo build -p dx-app --release --offline`；`tools/auto_release.py` 去掉已删文件补丁并改查 `dist/dx-app-<版本>.exe`；`rust/xtask` 版本字面量由 28 处减至 25 处，更新 `EXE_INPUTS`（5 项）/ `INSTALLER_INPUTS`（22 项）；`第三方组件许可.txt` 移除 Python/Tcl-Tk/pywebview/pythonnet/PyInstaller 条目并在阶段 10 收尾时彻底清理旧段落：定稿 8 节（1 VDD、2 nefcon、3 FFmpeg、4 adb、5 R8/D8、6 WebView2、7 Inno Setup、8 没有用到的）、249 行、14,074 B，全文不再出现上述旧组件名，无残留。**未完成（GAP）**：构建与发版工具仍为 Python/脚本——`host/version.py`、`tools/release.py`、`tools/auto_release.py`、`android/build.py`、`android/make_icon.py` 及 `tools/` 下少量 `.ps1`/`.bat`/`.cs` 脚本；`xtask build` 非 dry-run 仍委托 Python 构建器；`xtask` 仍未校验依赖哈希与完整构建（阶段 9 MINOR-2/GAP-1 沿用）。运行期已不依赖 Python。门禁/构建/真机/验证结论见阶段 10 报告与开发日志 §74.3/§75.1：门禁（`docs/evidence/stage10/gates/`，均 exit 0；独立 verifier 复跑同结果）：`cargo fmt --all -- --check` 0、`cargo clippy --workspace --all-targets --offline -- -D warnings` 0、`cargo test --workspace --all-targets --offline` 29 段 / 1265 passed / 0 failed、`xtask check` 37 suites / 1265 passed、`xtask verify-version` PASS（3.0.0，versionCode 76，25 literals checked）、Python unittest 44 tests OK。产物：`dist/dx-app-3.0.0.exe` 4,880,896 B / `C384A02360055BB53185F2006E58BE9F91FE3C71FC7A5A59C652C92CA322DB77`（`--version` 输出 `DroidExtend 3.0.0 (stage 7: gui-app-integration)`）；`dist/DroidExtend-Setup-3.0.0.exe` 28,161,677 B / `E659456FA46AEDCFD649254C9F85F7B88AAE2AEA03E53C4F3B12A14712EA8C5F`（07:13:43 MAJOR-1 修复后重建）；`dist/DroidExtend.apk` 162,083 B / `40AE4E42FB5C86485BF5B3EFD3705542FB9A148D32227145E096800F8938FC1D`（versionCode 76 / 3.0.0）；`第三方组件许可.txt` 249 行 / 14,074 B / 8 节。验证范围（无手机 GUI-only 真窗 e2e；平板 `d1de99c4` 重启后 RUNNING_LOCKED，无法启动 APK）：smoke 38/38 PASS（原始 36/38 中两项因旧 APK vc72 触发预期中文更新模态改判 N/A，并新增两项预期模态检查 PASS，`smoke.original.json` 保留；证据 `D:\probe_test\stage10-e2e\evidence\smoke\`，report.md / smoke.json / 16 张截图）；40 分钟 GUI 稳定性 06:55:52–07:35:56（`gui_stability.py --duration 2400 --interval 30`，约 80 samples，5/5 轻交互 PASS，RSS 约 25 MB，无崩溃、窗口存活；证据 `evidence\stability\`）；独立 verifier 结论 **PASS（限定边界）**，无未关闭 BLOCKER/MAJOR，MAJOR-1 已关闭（Inno 6.7.3 源码 + fixture + 重建哈希复核），MINOR-1 开放（`sync_autostart` 在隔离 `--data-dir`/便携副本且 `autostart=false` 时可能清掉本机已安装副本的全局自启项，本阶段不修，列为已知限制），MINOR-2（EVIDENCE-INDEX 重生成）在 07:38 归档后关闭；UNVERIFIED-1（真实 UAC 2.4.9→3.0.0 升级/卸载/`/DELETEUSERDATA`）、UNVERIFIED-2（真机 mirror 流式与 40 分钟真机稳定性）、UNVERIFIED-3（发布后更新检查/下载链端到端；真实 GitHub 发布已在 07:49 核对，见 ADR-013）。证据归档于 `docs/evidence/stage10/`（`gates/`、`smoke/`、`stability/`、`upgrade-fixture/`、`verifier-report.md`、`release/`、`EVIDENCE-INDEX.md`、`scripts/`），ZIP 为 `dist/Stage10-Evidence-and-Release.zip`。

**阶段 11 实施记录（2026-12-19）**：ADR-009 **已完成**。构建、改版本、发版与测试工具全部迁入 Rust `xtask`，仓库内 Python 开发工具移除，运行与构建不再需要 Python：

- `rust/xtask/src/build.rs`（约 1,600 行，15 tests）：原生 APK 7 步（JVM tests → `aapt2 compile` → `aapt2 link --java` → `javac` → D8（`r8-9.5.23.jar`，回退 `d8.bat`）→ `miniz_oxide` 打包 dex（固定时间戳 1980-01-01）→ `zipalign -f -p 4` → `apksigner` 签名并校验）；`exe`（`cargo build -p dx-app --release --offline` → `dist/dx-app-<ver>.exe`）；`installer`（ISCC：`DX_ISCC` → `%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe` → Program Files → PATH）；`build apk|exe|installer|all` 支持 `--dry-run` 与 `--json`。
- `rust/xtask/src/release.rs`（112,028 B）：`set-version`、`bump <major|minor|patch>`、`release [VERSION] [--bump] [--notes] [--message] [--build] [--prerelease] [--dry-run] [--branch] [--asset]`；更新 8 个文件 24 处版本字面量（`versionCode` 仅在版本字符串变化时 +1）；git add / commit / annotated tag / push（一次性 token URL）；GitHub API 经系统 `curl.exe`、token 走 stdin `--config -`；notes 无 `## 校验`/`### 校验` 时在正文末尾追加校验表；默认 `--noproxy *`，`DX_UPLOAD_PROXY` 切代理；token 读取顺序 `GITHUB_TOKEN` → `%USERPROFILE%\.config\droidextend\github.token` → `%LOCALAPPDATA%\DroidExtend\github.token`；git 取 `GIT_EXE` 或 PATH。
- `rust/xtask/src/autorel.rs`（58,262 B）：`auto-release [VERSION|--next] --notes <notes> [--asset ...] [--branch] [--no-bump] [--no-build] [--skip-gates] [--summary] [--dry-run]`；门禁顺序 fmt → clippy → build all → `cargo test --workspace --all-targets` → `xtask check` → verify_products；beta 正文恰 3 行 `⚠️极度不建议更新该beta版`；发布后校验 prerelease、警告行、body 中资产 size+sha256 与 latest 不指向 prerelease。
- `rust/xtask/src/main.rs`（1,966 行）：dispatch 与 `version` / `verify-version` / `hash` / `build-info` / `check`；`check_versions` 以 `rust/Cargo.toml` 的 `[workspace.package] version` 为唯一真源，检查 24 处字面量；旧委托 build/release 代码删除。
- 移除 Python 工具（`git rm`）：`host/version.py`、`tools/release.py`、`tools/auto_release.py`、`android/build.py`、`android/make_icon.py`、`tests/__init__.py`、`tests/test_release_notes.py`、`tests/test_stage9_packaging.py`、`tests/test_vdd_install_cmd.py`、`tests/cursor_samples/*.bgra`（4 个）；保留 `tests/fixtures/**`、`tools/*.ps1`、vdd bat、`tools/disp_probe.cs`、`tools/installer/*.iss`。测试迁入 Rust：`rust/xtask/tests/stage9_packaging.rs`（24 tests）、`rust/xtask/tests/vdd_install_cmd.rs`（20 tests），发布说明解析 9 个用例并入 `release.rs`（xtask 共 130 tests = 单元 86 + 24 + 20）。
- CI 与文档：`.github/workflows/rust.yml` 删 Python unittest 步骤并更新阶段 11 步骤名与 dry-run 笔记路径；`.github/workflows/ci.yml` 版本守卫改读 `rust/Cargo.toml`；`AGENTS.md` 重写为无 Python；`.github/CONTRIBUTING.md`、`PULL_REQUEST_TEMPLATE.md`、`SECURITY.md`、`tools/toolchain.lock.json`（去 python 块）、`tools/vdd_uninstall.ps1` 注释、`第三方组件许可.txt`（去 `make_icon.py` 提及；仍 8 节，现 247 行 / 13,916 B；阶段 10 时为 249 行 / 14,074 B）；`构建手机端 APK.bat` 改为 UTF-8（无 BOM）+ `chcp 65001` 包装（446 B、CRLF），调用 `cargo run --offline --manifest-path … -p xtask -- build apk %*`。
- 运行期缺陷修复（真机完整测试发现并修复，2026-12-19）：(a) mirror 模式画面裁剪/放大：`rust/dx-app/src/cli/gui.rs` 的 `build_session` 把 `settings.width/height`（1920x1080）传给 `MediaConfig`/`SessionConfig`，而 mirror 采集 rect 为被镜像显示器 2560x1600，gdigrab 只抓左上 1920x1080、平板 contain 放大；修复为 `stream_size` 在 mirror 模式以被镜像显示器原生分辨率作为采集/握手/触摸 rect，日志 `镜像模式：按被镜像显示器原始分辨率 2560x1600 输出，平板自适应显示`、`=== 投屏已开始：mirror 2560x1600@60 ===`，摘要显示 `镜像/mirror 2560x1600@60`；真机手机 3200x2136 截图显示完整 2560x1600 桌面（绿窗 bbox 误差 0/-1 px），触摸映射精确。(b) 设置页复选框状态不同步：`rust/dx-shell/web/app.js` 的 `pump()` 在 `pumpInFlight` 时早退，`applySet()` 等到旧 snapshot，`renderNav` 把复选框画回旧值；修复为 `pumpInFlight` 改 Promise 并加 `pumpAgain` 循环（`pumpOnce`），保证 set 后至少一次新 snapshot 再重绘；真机 mirror60 47/47 通过。
- 验证（缺陷修复前冻结）：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 退出 0；`cargo test --workspace --all-targets --offline` **39 套件 / 1367 passed / 0 failed / 0 ignored**；`xtask check` PASS（39 suites；1367 passed）；`xtask verify-version` PASS（3.0.1，versionCode 77，24 literals checked）；`xtask` 测试 130。实现基线 HEAD `9b92e4f`（阶段 11 改动当时在工作树，34 files changed +1045/-3539）；`Rust CI` run `50436720304` 在 `9b92e4f` success（同时修复 3.0.0 发布后失败的 3 个 `stage7_cli` 测试：测试环境 locale 假设，兼容 `DX_SYSTEM_LANG=en`）。发布后 CI 修复提交 `a7e9d90` 新增 1 个 CRLF 回归测试，修复后本地门禁为 31 套件 / 1368 passed / 0 failed / 0 ignored（`xtask` 单元 87）、`xtask check` PASS（39 suites / 1368 passed）、`xtask verify-version` PASS（3.0.1，versionCode 77，24 literals checked）；发布提交 `0278e50` 的 CI failure、`a7e9d90` 的 CI success、verifier 结论与 3.0.1 发布事实见 ADR-013 阶段 11 记录。
- 3.0.1 产物（真机缺陷修复后最终重建，2026-12-19）：`dist/DroidExtend.apk` versionCode 77 / 3.0.1 / minSdk 21 / targetSdk 34（`classes.dex` 与 3.0.0 相同）；`dist/dx-app-3.0.1.exe` 4,889,600 B / SHA256 `EC40D388…19D`（`--version` 输出 `DroidExtend 3.0.1 (stage 7: gui-app-integration)`，`STAGE` 常量未改）；`dist/DroidExtend-Setup-3.0.1.exe` 重新打包。各资产最终大小与 SHA256 以阶段 11 报告与发布 notes 末尾校验表为准。
- 独立 verifier 复验、真窗 e2e 与发布事实见阶段 11 报告、`docs/evidence/stage11/verifier-report.md` 与 ADR-013 阶段 11 记录。仍未实施：Rust crates 第三方许可清单（`cargo metadata` / `cargo deny`）、真实 UAC 安装/升级/卸载演练、`dx-update` 更新链与安装回执。

## ADR-010 标题栏方案：先运行时验证 hybrid，必要时全 HTML

**状态**：阶段 0 接受（阶段 0 运行时验证；阶段 7 定案；观感需产品确认；阶段 10 资源迁入 `rust/dx-shell/web`、打包布局更新）。

**背景**：当前标题栏为 hybrid：GDI 标题栏 + WebView2 region 挖洞 + HTML 右侧按钮。审计发现命中路径代码漂移（`_native_band` 只初始化 False、`_cap_wndproc` 可能装不上浏览器子窗口），且不处理 `WM_DPICHANGED`；`theme` 为 `auto` 时 GDI/DWM 固定深色，与页面主题不一致（M7）。已接受默认第 4 项要求阶段 0 先运行时验证 hybrid 命中，若脆弱优先全 HTML 标题栏 + 系统拖动，不盲目复刻死分支。

**决策**：

- 阶段 0 做运行时验证并留证：在 Win10/Win11、深/浅主题、100%/125%/150% DPI、跨屏、最大化/还原下记录命中区、拖动、按钮、关闭与主题表现；结论写入阶段 0 报告。
- 若 hybrid 行为稳定且可复现：阶段 7 用 `webview2-com` 像素级保留，并补齐 `WM_DPICHANGED`、主题一致与关闭逻辑。
- 若 hybrid 被判定脆弱或依赖不可控：优先改为全 HTML 标题栏 + 系统拖动（WebView2 内标题栏、拖动区、最小化/最大化/关闭按钮），不再复刻旧 hybrid 分支；观感变化需产品确认后实施。
- 原生 DWM 标题栏作为兜底选项，在 HTML 方案不满足需求或稳定性不足时再评估。
- 删除漂移的旧代码路径前必须完成运行时验证，不以静态推断代替实测。

**理由**：标题栏命中依赖窗口子类化与 WebView2 子窗口合成，静态分析无法确认；先验证可避免阶段 7 返工；hybrid 保留观感但脆弱，全 HTML 更易处理 DPI/主题且实现简单；直接复刻死分支会把历史问题带入 Rust；原生 DWM 稳定但风格变化最大。

**替代方案与否决原因**：

- **不做验证直接复刻 hybrid**：继承现有漂移与 DPI 问题，阶段 7 风险最高。
- **直接改全 HTML 标题栏**：不先验证就改变观感，可能违背产品预期。
- **采用原生 DWM 标题栏**：最稳但视觉变化明显，超出“前端原样复用”的范围。
- **继续使用 pywebview**：与 ADR-009 的最终目标冲突。

**影响**：`dx-shell` 的标题栏/窗口/DPI 模块方案取决于阶段 0 结论；若采用全 HTML，前端需增加标题栏拖拽与按钮适配；DPI 跨屏、主题、最大化与关闭都要纳入阶段 7 回归；阶段 0 需要真机截图与操作证据。

**验证 / 回滚**：阶段 0 提供运行时命中/拖动/DPI/主题证据；阶段 7 做 8 页、模态框、托盘、单实例、关闭、DPI 跨屏截图与交互回归，并与旧 UI 对照。失败时回退旧 pywebview 或旧 exe；若全 HTML 方案不通过，可回退 hybrid（需重新验证）或评估原生 DWM。

**阶段 7 实施记录（2026-12-19）**：标题栏定案并实施为**原生 DWM 标题栏**（ADR-010 兜底项，理由是原生最稳且避免复刻旧 hybrid 的命中/DPI 漂移）：`dx-shell` 使用系统原生标题栏与系统拖动，不再自绘或调用 `drag`（`WM_NCLBUTTONDOWN` 路径保留但新前端 `body.native-titlebar` 不再调用），前端隐藏旧 `#btnMin`/`#btnMax`/`#btnClose` 并通过 `win` 方法调用 `ShowWindow`/最大化/关闭；`theme_frame` 与 `DwmSetWindowAttribute(20/19)`、`body.light` 同步，浅色/深色/跟随系统与 8 设置页、模态在真窗回归 PASS（W1–W5，截图 53 张）。内嵌前端改由自定义协议 `dx://localhost` 承载（`assets.rs` 内嵌 `index.html`/`app.js`/`style.css` + `shim.js`：`window.ipc.postMessage` → `window.__dxResolve`，错误码见 `bridge.rs`），前端为 s7fe 修复版（冻结 SHA-256 `F157C69C…` / `AC58E7DC…` / `2AFF5244…`），旧 pywebview 前端与 `host/webui/web/` 页面结构保持兼容。未验证：DWM 暗色标题栏视觉（本机 `ColorPrevalence=1` 强调色覆盖截图恒为强调蓝）、多显示器/多 DPI 缩放、无 WebView2 Runtime 降级。结果见 `docs/evidence/stage7/gui/report.json` 与 `docs/evidence/stage7/implementation.md`。

**阶段 10 实施记录（2026-12-19）**：标题栏方案不变（原生 DWM 标题栏）。本阶段完成打包布局与资源内置调整：前端资源由 `host/webui/web/` 迁至 `rust/dx-shell/web/`（`app.js`、`index.html`、`style.css`、`assets/donate-alipay.png`、`assets/donate-wechat.png`），`rust/dx-shell/src/assets.rs` 改以 `include_str!` / `include_bytes!` 相对路径 `../web/*` 嵌入；`tools/installer/DroidExtend.iss` 的 `[Files]` 改为安装 `dist\dx-app-{#AppVer}.exe` 为 `{app}\DroidExtend.exe`，删除 `_internal\*` 行，`[Icons]`/`[Run]` 增加 `Parameters: "gui"`；安装包不再包含 PyInstaller 产物与 Python 运行时；`第三方组件许可.txt` 更新为 wry/webview2-com 调用与静态链接 WebView2LoaderStatic，移除 Python/pywebview/pythonnet/PyInstaller/Tcl-Tk 条目并彻底清理旧段落（定稿 8 节、249 行、14,074 B，无残留）。卸载保留数据、升级日志覆盖（`UninstallLogMode=overwrite`）、旧 `_internal`/`_runtime` 清理、防御性备份与自启清理见 ADR-005 阶段 10 记录。

## ADR-011 27184 触摸认证与最小提权 helper 评估

**状态**：阶段 0 接受（阶段 0 记录；阶段 6 已实施兼容认证（`AUTH=7`）；阶段 8 已实施 Android 客户端握手与滚动归一化（严格/兼容/关闭模式与旧主机超时兼容）；阶段 9 未开始最小提权 helper 评估，延后至阶段 10；阶段 10 未实施该评估，仍为未决项）。

**背景**：当前整个主机以管理员运行，`TouchServer` 绑定 `127.0.0.1:27184` 且无握手、认证或来源校验；本机非提权进程可连接并向提权进程注入鼠标事件，在 UIPI 下可能跨越完整性边界（H6）。触摸侧还叠加多连接、共享无锁注入、托盘不释放按键、NOTICE 类型不匹配等问题（H5）；桥接 `open_url`/`open_dir` 无白名单且页面无 CSP（H6）。已接受默认第 6 项要求阶段 0 记录 ADR、阶段 6/8 先加兼容认证、阶段 9 再评估拆最小提权 helper，不阻塞核心迁移。

**决策**：

- 阶段 6/8 为 27184 增加兼容认证：每会话 token/挑战握手，主机与 Android 配套；握手区分已认证与新/旧 APK 兼容路径，旧 APK 仍可连接或明确最低版本并提示更新，不得静默断连。
- 触摸服务保持单活跃连接；新连接接管前先释放旧注入状态，EOF 只释放本连接持有的状态；认证失败拒绝/限流并记录；修复运行中开关、托盘隐藏、NOTICE 强类型与看门狗。
- 认证与能力协商遵守 ADR-004：走兼容扩展与测试向量，不单边修改 9 字节记录格式。
- 桥接加固：`open_url`/`open_dir` 白名单、CSP、参数校验与最小暴露面；敏感操作（更新、驱动、显示）使用显式命令。
- 阶段 9 评估拆最小提权 helper：把 VDD、更新、驱动等提权操作下沉到最小 helper，主程序降权；评估对更新/驱动架构、UAC、安装器与关机 2 秒预算的影响。若不可行，则保留当前模型但记录风险、边界与缓解措施；该评估不阻塞阶段 0–8 的核心迁移。

**理由**：27184 是真实的本地攻击面，兼容认证能先降低风险而不切断旧 APK；单活跃连接 + 释放状态 + 认证 + 来源校验可同时覆盖 H5/H6；拆 helper 会改变更新与驱动架构，应在核心迁移稳定后评估；桥接白名单与 CSP 是低成本加固。

**替代方案与否决原因**：

- **继续无认证只依赖 localhost**：本机任意进程都可注入，管理员进程下风险不可接受。
- **直接启用强认证并拒绝旧 APK**：破坏旧 APK 兼容，用户被迫升级。
- **阶段 0 就拆提权 helper**：影响更新、驱动、安装器与关机预算，会阻塞核心迁移。
- **仅靠端口随机化或防火墙**：端口是现有契约，随机化无法阻止本机探测，也不能替代认证。

**影响**：Android 客户端需在阶段 8 做最小认证握手改动；`dx-input`/`dx-protocol` 增加握手、token 与认证状态；旧 APK 兼容矩阵纳入阶段 6/8 验收；阶段 9 需一次架构评估；桥接与页面需安全评审。

**验证 / 回滚**：loopback 单测覆盖溢出、旧连接、重连、多指、认证失败与旧 APK 兼容；真机手测点/拖/双击/右键/滚轮/长按/双指；验证运行中开关、托盘、断连释放、认证拒绝/限流与旧 APK 连接矩阵；做一次安全评审。回滚时认证可配置关闭/回退旧 `touch.py` 与旧 APK；helper 拆分失败则维持原架构并记录风险。

**阶段 6 实施记录（2026-12-19）**：兼容认证已在 `dx-input` 实施，遵守 ADR-004 的兼容扩展约束，未改 9 字节 `<BHHI>` 记录格式与动作 1..6，`dx-protocol` 未改（AUTH 常量与纯 Rust HMAC 位于 `dx-input::auth`，`dx-protocol` 的通用记录编解码可直接承载未知动作）：

- 动作码 `AUTH = 7`（`AUTH_VERSION`）；主机在 `auth != off` 时于 accept 后立即发送 9 字节挑战 `action=7, x=0xA001, y=1, z=nonce`（每连接随机 32 位；`AUTH_CHALLENGE_X`）；客户端回 4 条 9 字节响应 `action=7, x=0xA101+i, y=1, z=proof 第 i 个 u32 LE`（`AUTH_RESPONSE_RECORDS=4`、`AUTH_RESPONSE_X_BASE=0xA101`）；`proof = HMAC-SHA256(key=secret, msg = b"DroidExtend touch auth v1" || nonce_le)[0..16]`（`auth.rs` 纯 Rust 无依赖 SHA-256/HMAC，带 SHA-256 与 RFC 4231 HMAC 测试向量；比较为常量时间）。
- 模式：`off`（不挑战、忽略 AUTH 记录、全部放行）/ `compat`（**默认**：放行未认证旧客户端，仅记一次 `旧版手机客户端（未认证）已连接: {addr}（兼容模式放行）`）/ `strict`（未认证或 proof 错误即拒绝并记 `触摸认证失败: {addr}`）；默认 secret 为每 `TouchServer` 实例 32 随机字节；CLI `--touch-secret` / `--secret` 强制 32 字节 hex。
- 限流：10 s 滑动窗口内 ≥5 次认证失败进入 10 s 冷却：立即关闭新连接、不发挑战不写失败日志，仅记一次 `触摸认证失败次数过多，暂停接受连接 10 秒`；冷却结束后恢复（窗口/冷却时长/阈值可由 `input serve` 的 `--auth-window-ms`/`--auth-cooldown-ms`/`--auth-fail-threshold` 调整）。
- 单活跃连接与注入状态：新连接接管前先释放旧注入状态并重置手势；旧连接 EOF 只释放本连接持有的状态（H5 修复）；看门狗默认 2 s 周期、30 s 无动作释放；`release_input`（`控制窗口已关闭`）、断连/接管/停止/长时间无动作均记 `触摸手势已被重置（…）`；NOTICE 强类型（`ScreenOff`/`ScreenOn`/`AppGone`/`Other`）；`stop()` 幂等关闭监听与全部在途连接。
- 默认测试向量：secret `00 01 … 1f`、nonce `0x11223344` → challenge `0701a0010044332211`、proof `f1025801822045d2e282f36783648e02`；`dx-app input auth-vector` 可离线复算；Rust 与 Python 测试双向断言。
- 验证：`cargo test --workspace --offline` 36 个 test result、**1174 passed / 0 failed / 0 ignored**（其中 `dx-input` 单测 35 + `tests/loopback.rs` 16）；`tests/test_touch_stage6.py` **27 tests OK**、`old_reference.py` 45/45、`e2e_touch.py --loopback-only` 8/8；独立探针 `probe_input.py` 140/140、`probe_session.py` 80/80；真机 6 run 全过（`run3-strict`：旧 2.4.9 APK 被拒 6 次并触发冷却日志；`run5-disconnect`：force-stop 后 154.5 ms 释放）；独立验证员最终报告 **PASS（限阶段 6 冻结边界）**，保留项 MINOR-1/2、OBS-1..8、GAP-1（Rust CLI 无 GUI/托盘调用方，阶段 7 补 `release_input` 端到端）、UNVERIFIED-1..5 见 `docs/evidence/stage6/verifier-report.md`。阶段 6 未做：Android 客户端认证握手（阶段 8，本次未改 Java/APK）、桥接 `open_url`/`open_dir` 白名单与 CSP、拆最小提权 helper（阶段 9 评估）。回滚：`--touch-auth off` / `compat`，或重装 2.4.9 回退旧 `host/touch.py`。

**阶段 8 实施记录（2026-12-19）**：Android 客户端按 ADR-004 兼容扩展完成握手与滚动归一化；`rust/**` 与 `host/**` 未改，9 字节 `<BHHI>` 记录格式、动作 1..6、`AUTH=7` 与主机侧 `dx-input` 实现均未改（阶段 8 只改 Android 客户端、构建与 CI）：

- `TouchAuth.java`（纯 Java，无 Android 依赖）：`parseSecret` 接受 64hex 并容忍空格/冒号/短横；`fingerprint = SHA-256(secret)` 前 8 个 hex；`proof = HMAC-SHA256(secret, b"DroidExtend touch auth v1" || nonce_le)[0..16]` 分 4 块 u32 LE 写入 4 条 9B 记录 `action=7, x=0xA101+i, y=1`；解析 challenge `action=7, x=0xA001, y=1, z=nonce`。冻结向量：secret `00..1f`、nonce `0x11223344` → challenge `0701a0010044332211`、proof `f1025801822045d2e282f36783648e02`、36 B 响应；`TouchAuthTest` 28/28。
- 模式与旧兼容：`off` 不发 challenge、保持旧行为；`compat`/`strict` 下客户端带密钥时连接后读 9 B challenge，累计超时 `AUTH_CHALLENGE_TIMEOUT_MS=2000`：0 字节且超时视为旧主机（无认证）legacy 继续；0 字节 EOF 在 strict 拒绝；非 challenge 记录拒绝；收到 challenge 后直写 36 B 响应并 flush，等 `AUTH_CONFIRM_TIMEOUT_MS=250`（EOF/异常=拒绝，读超时=成功）；AUTH 不经过 `InputQueue`。错误密钥不降级 legacy：被拒后按 1000/5000/700 ms 退避（实际 1s→2s→4s→5s）重试，永不回退明文；写失败仅当 socket 为当前连接时关闭。关键修复：挑战等待由 300 ms 提高到 2000 ms（`adb reverse` 下 adbd 先接受设备侧 TCP、主机 accept 延迟约 1.06 s；与旧 Python 主机约 2.06 s 才发 challenge 的实测接近，见 OBS-3）。
- 设置与密钥：设置页「触摸认证（可选）」输入/保存/清除 64hex 密钥，显示当前状态与「指纹 xxxxxxxx」，持久化 `SharedPreferences droidextend/touch_auth_secret`（`Prefs.TOUCH_AUTH_SECRET`、`touchSecret`/`setTouchSecret`）；`am start -n com.droidextend/.MainActivity --es touch_secret <64hex>` 仅内存覆盖本次进程、不落盘、不覆盖设置页值，`onNewIntent` 重新应用；未设置密钥保持旧行为；不改 `AndroidManifest.xml` 与权限。
- 滚动归一化：`TouchMath.java` 以 `k=videoWidth/viewWidth` 对两轴同比例换算 `dx=(mx-lastCx)*k`、`dy=(my-lastCy)*k`（旧版仅 X 乘 aspect，1.6× 偏差），协议不变（SCROLL 的 `z` 内两个 signed i16）；`TouchMathTest` 15/15，原 `InputQueueTest` 全过。
- 构建与 CI：`android/build.py` 新增 `[0/7]` JVM 测试步骤（`run_jvm_tests`，失败即终止）；`.github/workflows/ci.yml` 新增「触摸认证与滚动归一化测试 / Touch auth and scroll math tests (plain JVM)」步骤（编译运行 `TouchAuthTest`/`TouchMathTest`，`InputQueueTest` 由既有步骤覆盖）。
- 验证：JVM `InputQueueTest` 全过、`TouchAuthTest` 28/28、`TouchMathTest` 15/15；`python android\build.py` 构建 vc72/3.0.0-beta.7 APK 157,987 B（SHA-256 `419839700d2ae33b83fc51209e4fe3afebee036bdcd1dd511ee11ef2dea9c8ce`；minSdk 21 / targetSdk 34；v1/v2/v3 签名通过；证书 SHA-256 `ab3adb4388901843afc76e19f03772806a0c54ef3f2d3309b3fde54471170072` 与 2.4.9 一致）。真机矩阵（小米平板 `d1de99c4`，Android 17）7 格 PASS + 1 格 lifecycle PARTIAL：旧 APK 2.4.9+compat、旧 APK+strict（拒绝 6 次并冷却）、新 APK vc72+正确密钥+strict、新 APK+错密钥+strict/compat（拒绝且不注入）、新 APK+无密钥+compat（legacy 放行）、新 APK+正确密钥+旧 Python host 2.4.9（约 2.06 s 后 legacy 继续）、新 APK+密钥+strict+`--smoke-lifecycle`（PARTIAL：初始与 HOME 后点击均注入，SLEEP→WAKEUP 后重建正常；after_sleep 点击因设备安全锁屏未达应用，属设备限制）。strict-pass 原始 `report.json` 唯一失败为拖拽序列容差（多 1 条 MOVE tick，超 11 tick≈0.43px），离线以 margin 24 tick≈0.94px 对已存 `record.jsonl` 复算通过（原始失败记录保留）；4 组失败尝试归档于 `docs/evidence/stage8/e2e/failed_attempts/`。未验证：双指滚动真机（adb 单指限制）、锁屏解锁后点击、真实 GUI 主机密钥透传（beta.7/beta.8 GUI 仍走旧 Python host 等价 auth off，需 `dx-app session --touch-auth/--touch-secret`）、主机 GUI 展示指纹、独立 verifier 复审（阶段 8 未出独立验证报告）。回滚：旧 APK 2.4.9 同签名 `adb install -r -d` 降级；新 APK 不设密钥=旧行为；主机 `--touch-auth off` 或旧 `host/touch.py` 可配旧/新 APK；源码可 revert `14fe09d`/`26f228d`。详见 `docs/阶段8-Android客户端适配.md` 与 `docs/evidence/stage8/REPORT.md`。

**阶段 10 实施记录（2026-12-19）**：最小提权 helper 拆分的评估在阶段 10 **未实施**（阶段 10 范围集中在默认 Rust GUI 宿主切换与 Python 运行时移除，未拆分为独立提权 helper）；触摸认证仍沿用阶段 6 的 `AUTH=7` 兼容认证与阶段 8 的 Android 客户端握手，Rust GUI 侧认证模式保持 `compat` 硬编码；该项作为未决安全项留待后续评估，详见阶段 10 报告。

## ADR-012 Rust 工具链、CI 与发布工具链固定校验

**状态**：阶段 0 接受（阶段 0 准备；阶段 1 已生效：固定工具链、`Cargo.lock` 与 CI；阶段 2/3/4/5/6/7/8 沿用；阶段 9 扩展到版本校验/哈希/构建与发布 dry-run、工具链清单与 CI 步骤，真实构建仍委托既有构建器；阶段 10 `release.py` 的 `build_exe` 改为 cargo 构建 `dx-app`、版本字面量 25 处、CI 移除 Python 步骤；阶段 11 构建/发版/测试工具链原生 Rust 化、Python 开发工具移除、CI 去 Python，版本真源为 `rust/Cargo.toml`，依赖哈希自动校验仍开放）。

**背景**：本机没有 rustc/cargo/rustup，也没有 `g++`/`gcc`，但已有 MSVC 2022（`D:\msvc2022`）、WebView2 158 与 Inno Setup 6；§2 曾建议 GNU 工具链，审计修订建议 MSVC。发布侧可复现性不足：`tools/sdk` 被忽略且无校验和，`sdk_manifest` 与 `provision2.py`/CI 的扩展版本漂移，keystore 缺失时自动随机生成且密码硬编码，CI 不构建签名 APK，Inno 路径硬编码、无依赖锁定，`.spec` 过期且硬编码开发机路径，`release.py` 使用 `git add -A` 并跳过同名资产，notes 校验缺失（M9）。已接受默认第 1 项与第 13 项确认 rustup + MSVC + CI 及 Windows 10 2004+/11 x64 支持范围。

**决策**：

- Rust 采用 stable 工具链（rustup 安装，目标 `x86_64-pc-windows-msvc`）与 MSVC 2022；图形依赖用 `windows-rs`/`webview2-com`；用 `rust-toolchain.toml` 固定版本与 rustfmt/clippy 组件，`Cargo.lock` 入库，CI 与本地使用同一固定工具链。
- 阶段 1 CI 在 Windows runner 上运行 `cargo fmt --check`、`cargo clippy -- -D warnings`、`cargo test`，并验证最小程序可编译、单测有实际输出；不替换发布流程。阶段 9 增加 APK/exe/安装包的完整构建、`xtask check`、notes/CHANGELOG 门禁与（受控环境下的）签名 APK 构建。
- 发布工具链固定与校验：`xtask provision`/`check` 固定并校验 Android SDK/build-tools/platform/R8、Inno Setup、迁移期 PyInstaller 与依赖哈希；`sdk_manifest` 收敛为单一真源并修正扩展版本漂移；keystore 缺失时失败并说明配置方式，禁止自动随机生成与硬编码密码；`.spec` 改为生成物或去除硬编码路径；`release.py` 的 `git add -A` 改为限定路径；同名资产、双语 notes 与 CHANGELOG 完整性纳入门禁；`release --dry-run` 零副作用。
- 支持矩阵为 Windows 10 2004+/11 x64 + 系统 WebView2 Runtime；不构建 ARM64、Win7/8；WebView2 缺失由安装器/启动检查提示。
- 构建记录 `rustc`、工具链与关键依赖版本/哈希；工具链升级需单独提交并附 ADR 修订或新 ADR。

**理由**：本机已有 MSVC 且无 GNU 工具链，`windows-rs`/COM 与 MSVC 生态一致，能减少安装与链接问题；固定工具链与哈希直接修复 M9 的不可复现与漂移；CI 运行 fmt/clippy/test 保证每阶段有真实测试证据而非“已编译”；固定清单让阶段 9 的 `xtask provision` 可验证、可审计。

**替代方案与否决原因**：

- **采用 GNU 工具链**：本机缺 `g++`/`gcc`，需额外安装且与 Windows COM/windows-rs 生态不一致。
- **跟随 latest、不固定版本**：构建不可复现，阶段间差异无法归因。
- **CI 只做编译不跑测试**：违背 §9 的验收门禁。
- **继续依赖 Python 构建/发布链**：与 ADR-009 的最终去 Python 目标冲突，且保留 M9 的漂移问题。
- **支持 ARM64/Win7**：超出确认范围，增加 Win32/WebView2 兼容成本。

**影响**：阶段 0 需安装 rustup/MSVC 组件并准备 CI；阶段 1 落地 workspace 与 CI 基线；阶段 9 需管理签名密钥、Android keystore 与 token（不得入库）；PyInstaller 在阶段 10 移除后从固定清单删除，需同步修订本 ADR。

**验证 / 回滚**：阶段 1 验证最小程序 + fmt/clippy/test 实际输出与 CI 绿灯；`xtask check` 校验工具链/依赖哈希与 manifest 一致性；在干净环境重建产物比对哈希。工具链或清单变更按提交回滚；阶段 9 前保留旧 Python 发布链作为回退，失败回退上一阶段 tag。

**阶段 1 实施记录（2026-12-15）**：已落地 `rust/rust-toolchain.toml`（固定 `1.100.1`，minimal + rustfmt/clippy）、`Cargo.lock` 入库与 `.github/workflows/rust.yml`（固定 1.100.1；`fmt --check`、`clippy -D warnings`、`test --workspace --all-targets`、`dx-app --version/--help` 冒烟、`xtask version/check`；CI 不使用 `--offline`，以便干净 runner 拉取 `serde`/`serde_json`）。本机以该固定工具链通过 fmt/clippy/test/`xtask check`，结果见 `阶段1-工作区与应用骨架.md` §3。阶段 1 提交尚未推送，远端 CI 绿灯待验收推送后确认；阶段 9 的完整构建、签名、工具链清单校验仍未实施，`xtask` 目前只校验成员/版本与测试套件，不校验哈希。

**阶段 2 实施记录（2026-12-16）**：继续使用固定 `1.100.1` 与 `Cargo.lock`（新增 `miniz_oxide` 0.8.9、`adler2` 2.0.1 后 4164 B）；`.github/workflows/rust.yml` 未改，仍跑 fmt/clippy/test、`dx-app --version/--help` 冒烟与 `xtask version/check`。本机全量：24 套件 586 tests、fmt/clippy/xtask 全过（`docs/evidence/stage2/gates-2026-12-16.txt`）；阶段 2 实现提交 `324bef9`、tag `stage2-device` 与预发布 3.0.0-beta.3 已推送，远端 CI 结果记录于 `docs/evidence/stage2/github-actions-rust-ci-*.json`；验收后按用户 m53737 仅改 `tools/release.py`（beta 正文强制三行警告）并新增 `tools/auto_release.py`（编排 bump/门禁/构建/`release.py`/API 校验），工具链、`rust.yml` 与 `Cargo.lock` 未因此变化；`xtask` 仍不校验依赖哈希/完整构建（阶段 9）。

**阶段 3 实施记录（2026-12-16）**：继续固定 `1.100.1` 与 `rust.yml`（未改）；阶段 3 未新增依赖，`Cargo.lock` 因工作区版本 bump 为 `3.0.0-beta.4` 更新为 4180 B（SHA-256 `2bb73574…5420`，依赖树未增删）。`xtask` 阶段号更新为 3（`protocol-and-session`），`check` 覆盖 33 套件 873 tests；`docs/evidence/stage3/gates-rust.txt`、`gates-python.txt` 记录本机全量（Python 259）。阶段 3 实现提交 `7526988`（tag `stage3-protocol-session`）后按用户 m54231 由 `tools/auto_release.py` 自动发布 3.0.0-beta.4；收尾提交 `e5f9886`，发布提交 `e327452`（仅 `APP_DATE` 更新为 2026-12-17，tag `v3.0.0-beta.4` → `e327452`）；GitHub Actions `Rust CI` run `49840877062` 在 `e327452` 上 success（`docs/evidence/stage3/github-actions-rust-ci-e327452.json`）。bump 联调修复了 `auto_release.bump_versions` 的硬编码测试身份（settings 互操作 fallback 改为正则同步，session 互操作改为运行时解析 `dx-app --version`/源码常量），`release.py` 与 `rust.yml` 未改；`xtask` 仍不校验依赖哈希/完整构建（阶段 9）。

**阶段 4 实施记录（2026-12-18）**：继续固定 `1.100.1` 与 `rust.yml`（未改）；阶段 4 未新增依赖，`Cargo.lock` 仅随工作区版本 bump 更新。`xtask` 报告阶段 4（`display-control`）；实现提交 `c23e8a2`（tag `stage4-display-control`）；独立验证与本地门禁为 34 套件 963 测试全过（0 failed / 0 ignored），fmt/clippy `-D warnings` 通过，详见 `docs/evidence/stage4/gates-rust-frozen-verifier.txt` 与 `verifier-report.md`。按用户 m54231 由 `tools/auto_release.py` 自动发布 3.0.0-beta.5：发布提交 `045e069565a5d0619175a2fc934d9dbd7155b3ee`（tag `v3.0.0-beta.5` → `045e069`），发布校验摘要 `docs/evidence/stage4/auto-release-3.0.0-beta.5.json`（1,319 B，6 资产、`latest` 仍为 `v2.4.9`）；GitHub Actions `Rust CI` run `50112920633` 在 `045e069` 上 success（归档 `docs/evidence/stage4/github-actions-rust-ci-045e069.json`，1,864 B）；`release.py` 与 `rust.yml` 未改；`xtask` 仍不校验依赖哈希或完整构建（阶段 9）。

**阶段 5 实施记录（2026-12-18）**：继续固定 `1.100.1` 与 `rust.yml`（未改）；阶段 5 **未新增外部依赖**，`Cargo.lock` 因工作区版本 bump 更新为 4193 B（SHA-256 `bd5c133031fbc093d977c7bd18aecd5289a5eca435901059a16d1828e43caf56`），仅新增 `dx-session`/`dx-app` 对本地 `dx-media` 的路径依赖，外部依赖树未增删。`xtask` 报告阶段 5（`media-capture`）；本地全量门禁 **26 个 test result、1114 passed / 0 failed / 0 ignored**，`fmt --check`、`clippy --workspace --all-targets -- -D warnings`、`xtask check` 全过（`docs/evidence/stage5/gates-rust-final.txt`，独立验证员 wave1 1113 + H-08 新增 1 单测）；Python **318 tests OK**（`gates-python-final.txt`）。阶段 5 实现与发布合为发布提交 `0754ab54f5d93973eae2650adfd86a6d7b34d84e`（阶段 tag `v3.0.0-beta.6`，对象 `ce0840dad1aacfd9ca6d1cbcf24fe30a71b5fd07`，指向该提交）；按用户 m54231 由 `tools/auto_release.py` 自动发布 3.0.0-beta.6，发布校验摘要 `docs/evidence/stage5/release/auto-release-3.0.0-beta.6.json`、CI 归档 `docs/evidence/stage5/release/github-actions-rust-ci-0754ab5.json`（run `50326151361` success）；`release.py` 与 `rust.yml` 未改；`xtask` 仍不校验依赖哈希或完整构建（阶段 9）。

**阶段 6 实施记录（2026-12-19）**：继续固定 `1.100.1` 与 `rust.yml`（未改）；阶段 6 **未新增外部依赖**，`Cargo.lock` 因工作区版本 bump 更新（bump 前 4206 B，仅新增 `dx-app` 对本地 `dx-input` 的路径依赖，外部依赖树未增删；bump 后哈希以发布提交为准）。`xtask` 报告阶段 6（`input-touch`）；本地全量门禁 **36 个 test result、1174 passed / 0 failed / 0 ignored**，`fmt --check`、`clippy --workspace --all-targets --offline -- -D warnings`、`xtask check` 全过（TEMP/TMP 指向工作区内 `rust\target\tmp\test-temp`，cargo `--offline`）；Python `tests/test_touch_stage6.py` **27 tests OK**、`old_reference.py` 45/45、`e2e_touch.py --loopback-only` 8/8。阶段 6 实现与发布合并为发布提交 `ed2ea3f314dbbb98aafdecfbf13263257826ce6e`（分支 `rust-rewrite`，父 `16943ff`），annotated tag `v3.0.0-beta.7` → `ed2ea3f`，按用户 m54231 由 `tools/auto_release.py` 自动发布 3.0.0-beta.7（6 资产，`prerelease=true`、三行警告、`latest` 仍 v2.4.9，API 校验 2026-12-19T03:50:46+08:00；校验摘要 `docs/evidence/stage6/release/auto-release-3.0.0-beta.7.json`，1,315 B；发布轮 Python 345 tests OK / 110.174 s）。CI：`Rust CI` run `50375507171` 在 `ed2ea3f` 上 failure，唯一失败为 `dx-input` 测试未设 rect 读取真实虚拟桌面（开发机 2560×1600 vs runner 1024×768，test-only 环境依赖，非产品缺陷）；按 fix-forward 不改 tag/资产，收尾提交 A `a45d1f1027b0a6f874c70d1f049ccb3c6402ca62`（父 `ed2ea3f`，10 文件 +174/-40）仅含两处 test-only 修复（`injector.rs` 测试补 `set_rect`；`dx-session` `stage3_contract.rs` 时序竞争并入 `wait_until`）与文档/证据回填。A 的 `Rust CI` run `50379988809` 为 **success**（job `155429725376` 10 步全过，`cargo test` 与 `xtask check` 各 1,174 passed = 2,348 passed / 0 failed / 0 ignored）；独立发布后核对 `docs/evidence/stage6/release/post-release-verification.md`（27,043 B，SHA-256 `c5a166da…5b6`）结论 PASS（44/44 项核对通过，含 fix-forward 处置）；发布后索引 `docs/evidence/stage6/EVIDENCE-INDEX.md`（36,372 B，SHA-256 `1f4aeb3c…1238`）覆盖 176 文件 / 7,352,257 B（`evidence-stats.json` 保持 170 文件 / 7,290,159 B 发布时快照）。`release.py` 与 `rust.yml` 未改；`xtask` 仍不校验依赖哈希或完整构建（阶段 9）。

**阶段 7 实施记录（2026-12-19）**：继续固定 `1.100.1` 与 `rust.yml`（未新增 CI 步骤）；阶段 7 **新增外部依赖** `tao 0.38` 与 `wry 0.58`（仅 Windows 目标，`dx-shell` 使用；`serde_json` 沿用），并新增工作区成员 `dx-shell` 与 `dx-app` → 本地 `dx-shell` 路径依赖，`Cargo.lock` 更新为 66,614 B（bump 后才含工作区版本 3.0.0-beta.8，bump 后哈希以发布提交为准）；`dx-shell` 另依赖 `dx-session` / `dx-update` / `dx-core`。合并门禁：`cargo fmt --all --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 全过，`cargo test --workspace --all-targets --offline` **29 个 test result 段、1243 passed / 0 failed / 0 ignored**（dx-shell 45、dx-app 111 等），`tests/test_webui_stage7.py` 63 tests OK。冻结真窗候选 debug `dx-app.exe` 8,319,488 B、SHA-256 `86F667134504E79D0258CB495F0594A70B176E6A0558F6160C1C4300E4BBB56C`。阶段 7 改动经 worktree `droid-extend-s7merge` 合入并已发布：按用户 m54231 由 `tools/auto_release.py` 自动发布 3.0.0-beta.8，release 提交 `e54ee78a7276ac24752dff7ab61fde9c4ce737c4`、annotated tag `v3.0.0-beta.8`、发布页 https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.8 ，`prerelease=true`、三行警告（`warning_lines=3`）、`latest` 仍 v2.4.9；6 个资产（Setup 41,532,312 B、APK 153,891 B、dx-app 4,876,288 B、中英验收报告、证据 zip 6,007,003 B）大小与 SHA-256 校验一致（API 核对 2026-12-19T05:51:26+08:00，校验摘要归档 `docs/evidence/stage7/release/auto-release-3.0.0-beta.8.json`，1,313 B；CI 结论未核对，本记录不写）；`release.py` 与 `rust.yml` 未改；`xtask` 仍不校验依赖哈希或完整构建（阶段 9）。

**阶段 8 实施记录（2026-12-19）**：继续固定 `1.100.1` 与 `rust.yml`（未新增 Rust CI 步骤）；阶段 8 **未改 `rust/**` 与 `host/**`、未新增 Rust 依赖**，`Cargo.lock` 保持 66,614 B。阶段 8 只改 Android 客户端与构建/CI：`TouchAuth.java`/`TouchMath.java`（新增）、`InputClient.java`/`MainActivity.java`/`Prefs.java`（修改）及 JVM 测试 `TouchAuthTest.java`/`TouchMathTest.java`（新增）、`android/build.py`（新增 `[0/7]` JVM 测试）、`.github/workflows/ci.yml`（新增「触摸认证与滚动归一化测试」步骤，+23 行）。基线 beta.8 `e54ee78`，实施提交 `26f228d`，merge commit `14fe09d` 合入主树；构建验证的 APK 基于 vc72/3.0.0-beta.7（阶段 8 未改版本号，vc73/3.0.0-beta.8 的 Manifest 保持合入时值），157,987 B、SHA-256 `419839700d2ae33b83fc51209e4fe3afebee036bdcd1dd511ee11ef2dea9c8ce`；JVM `InputQueueTest` 全过、`TouchAuthTest` 28/28、`TouchMathTest` 15/15；真机 7 格 PASS + lifecycle PARTIAL，证据 136 文件 8,841,072 B（`docs/evidence/stage8/`）；阶段 8 未做独立 verifier 复审。beta.9 已由 `tools/auto_release.py` 发布（versionCode 73→74，APK 随 beta.9 重建，`rust/Cargo.lock` 仅随工作区版本 bump 更新）：release 提交 `4aeae85641d11fb683f116199d26d3a20c406dec`（短 `4aeae85`），annotated tag `v3.0.0-beta.9`，发布页 https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.9 ，`prerelease=true`、三行警告已校验、`latest` 仍为 v2.4.9，API 核对时间 2026-12-19T06:11:41+08:00；6 个资产大小与 SHA-256 全部一致（DroidExtend-Setup-3.0.0-beta.9.exe 41,536,718 B SHA-256 `f7cc9b4dab4a1cdf9e591375003988ea152205b5fbc976f7a577911016adcd4a`；DroidExtend.apk 162,083 B SHA-256 `b253885d4b1abe269ff99e86bf9d87a37e0340c6173e3cc548ea7b849ee23824`；dx-app-3.0.0-beta.9.exe 4,876,288 B SHA-256 `eab059f083050794059ce3bbd7ec145fdb45db624824153b2d79685661a3c3ec`；Stage8-AcceptanceReport-zh.md 37,923 B SHA-256 `50caee984c9bc152ac17f59834c99fcb0c4d3a463b491581a891ab5b806d2bbe`；Stage8-AcceptanceReport-en.md 30,574 B SHA-256 `f6bf0f396ec741070dafe532b3d604935ae1358de3ba99faf0b9ac16fa03c8aa`；Stage8-Evidence-and-Android-Client.zip 4,475,374 B SHA-256 `70e835fb05a069e4b810a6cdd9b45826e46da2249ec5b1e588d6e6e9099e74e5`），摘要归档 `docs/evidence/stage8/release/`；CI 结论未在此核对；`release.py` 与 `rust.yml` 未改；`xtask` 仍不校验依赖哈希或完整构建（阶段 9）。

**阶段 9 实施记录（2026-12-19）**：阶段 9 落地构建与升级链工具链：`rust/xtask/src/main.rs` 2,666 行 87,804 B（`xtask` 35 tests），新增 `verify-version`（28 处版本字面量）、`hash`（自含 FIPS 180-4 SHA-256）、`build-info`（`repo_root()` 解析，修复 MAJOR-1 的 `rust/` cwd 下 `version_code=null`）、`build <apk|exe|installer|all> [--dry-run]` 与 `release --dry-run`（零副作用）；`xtask check` 先校验版本再跑测试，本地 **36 suites / 1193 passed / 0 failed / 0 ignored**；`tools/toolchain.lock.json` 新增 2,078 B，固定 Rust 1.100.1 MSVC、build-tools 34.0.0 / android-34 / R8 9.5.23、Inno Setup 6.7.3、Python 3.14.7，并记录 6 个产物 SHA-256（本地缺失、未自动强制校验，MINOR-2/GAP-1 开放）；`android/build.py` 删除 `keytool -genkeypair` 自动生成与硬编码密码，缺 keystore 在 `[7/7] sign` 报可操作错误，新增 `DX_KEYSTORE`/`DX_KS_PASS`/`DX_KS_ALIAS` 与 `--debug` 指引；`.github/workflows/rust.yml` 87 行 2,920 B（+38/-2）：paths 扩到 9 个版本源，新增必需步骤 `xtask version / verify-version / hash --json / build-info --json rust/Cargo.toml` 与 `python -m unittest tests.test_stage9_packaging -v`，build/release dry-run 为 `continue-on-error` 信息性步骤，末步 `xtask check`；`tests/test_stage9_packaging.py` 15 tests（ISS 6、keystore 守卫 2、xtask 3、rust.yml 4）。验证：`cargo test -p xtask --offline` 35 passed、clippy/fmt 通过、`xtask verify-version` PASS（`3.0.0-beta.7, versionCode 72, 28 literals checked`）、`xtask hash` exit 0、`build apk --dry-run` 9 项 7 缺（零写入）、`exe --dry-run` 4/4、`installer --dry-run` 9/23 缺、`release --dry-run` exit 0、Python 15 tests OK、ISCC 6.7.3 编译修改后 ISS PASS（17.438 s → 41,530,777 B，仅既有 warning）。独立 verifier（`stage9-verifier-2`）：首轮 FAIL 仅 MAJOR-1（`build-info` 用 `env::current_dir()`；已修复并复核关闭）+ MINOR-1（文档）；复验 **PASS（本地可验证边界，无未关闭 BLOCKER/MAJOR）**；开放 MINOR-2（`toolchain.lock` 6 个产物哈希无自动校验）、MINOR-3（文档数字，已由 `lead-addendum.md` 修正）、OBS-1..4/6/7/8、GAP-1/2；UNVERIFIED：真实 APK/EXE/安装器构建、真实 UAC 安装/升级/卸载、`dx-update` 端到端、GitHub Actions runner 实跑、`release.py`/`auto_release.py` 运行（beta.10 由 `auto_release` 执行）、旧 2.4.9 升级演练。证据 16 文件 233,031 B（`docs/evidence/stage9/`）。`release.py` 逻辑未改；真实构建与 `dx-update` 仍留阶段 10。阶段 9 的 `v3.0.0-beta.10` 预发布已于 2026-12-19 06:28:51 发布：commit `7d2bd0388c939c32e6f78ed1c98dcddc2c90422d`（短 `7d2bd03`）、tag `v3.0.0-beta.10`、URL https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.10 、`prerelease=true`、`latest=v2.4.9`，6 个资产大小/SHA-256 与 API 一致（CI 结论未含）；详见开发日志 §73.3 与阶段 9 报告 §8.3。

**阶段 10 实施记录（2026-12-19）**：固定工具链 `1.100.1` 与 `rust.yml` 主体（`xtask check` 等）沿用；阶段 10 **未新增外部依赖**，`Cargo.lock` 仅随工作区版本 bump 为 3.0.0 更新；因移除旧 Python 构建链，`rust/xtask/src/main.rs` 的 `check_versions` 去掉两个已删除的 interop 测试文件检查，版本字面量由 28 处减至 25 处（fixture 断言更新），`EXE_INPUTS` 由 4 项改为 5 项、`INSTALLER_INPUTS` 由 23 项改为 22 项，`build` 步骤说明改为 `cargo build -p dx-app --release`；`tools/auto_release.py` 的 `bump_versions` 对已删除的 interop 测试改为存在才 patch，`verify_products` 改为要求 `dist/dx-app-<版本>.exe`；`.github/workflows/ci.yml` 移除 Python setup/compileall/unittest 步骤；`rust.yml` 的 `paths` 触发把已删除的两个 interop 测试换成 `rust/dx-app/src/cli/gui.rs` 与 `rust/dx-shell/src/assets.rs`；`tools/release.py` 的 `build_exe` 改为 cargo 构建 `dx-app`。门禁、构建与真机结果见阶段 10 报告与开发日志 §74.3/§75.1：门禁（`docs/evidence/stage10/gates/`，均 exit 0；独立 verifier 复跑同结果）：`cargo fmt --all -- --check` 0、`cargo clippy --workspace --all-targets --offline -- -D warnings` 0、`cargo test --workspace --all-targets --offline` 29 段 / 1265 passed / 0 failed、`xtask check` 37 suites / 1265 passed、`xtask verify-version` PASS（3.0.0，versionCode 76，25 literals checked）、Python unittest 44 tests OK。产物：`dist/dx-app-3.0.0.exe` 4,880,896 B / `C384A02360055BB53185F2006E58BE9F91FE3C71FC7A5A59C652C92CA322DB77`（`--version` 输出 `DroidExtend 3.0.0 (stage 7: gui-app-integration)`）；`dist/DroidExtend-Setup-3.0.0.exe` 28,161,677 B / `E659456FA46AEDCFD649254C9F85F7B88AAE2AEA03E53C4F3B12A14712EA8C5F`（07:13:43 MAJOR-1 修复后重建）；`dist/DroidExtend.apk` 162,083 B / `40AE4E42FB5C86485BF5B3EFD3705542FB9A148D32227145E096800F8938FC1D`（versionCode 76 / 3.0.0）；`第三方组件许可.txt` 249 行 / 14,074 B / 8 节。验证范围（无手机 GUI-only 真窗 e2e；平板 `d1de99c4` 重启后 RUNNING_LOCKED，无法启动 APK）：smoke 38/38 PASS（原始 36/38 中两项因旧 APK vc72 触发预期中文更新模态改判 N/A，并新增两项预期模态检查 PASS，`smoke.original.json` 保留；证据 `D:\probe_test\stage10-e2e\evidence\smoke\`，report.md / smoke.json / 16 张截图）；40 分钟 GUI 稳定性 06:55:52–07:35:56（`gui_stability.py --duration 2400 --interval 30`，约 80 samples，5/5 轻交互 PASS，RSS 约 25 MB，无崩溃、窗口存活；证据 `evidence\stability\`）；独立 verifier 结论 **PASS（限定边界）**，无未关闭 BLOCKER/MAJOR，MAJOR-1 已关闭（Inno 6.7.3 源码 + fixture + 重建哈希复核），MINOR-1 开放（`sync_autostart` 在隔离 `--data-dir`/便携副本且 `autostart=false` 时可能清掉本机已安装副本的全局自启项，本阶段不修，列为已知限制），MINOR-2（EVIDENCE-INDEX 重生成）在 07:38 归档后关闭；UNVERIFIED-1（真实 UAC 2.4.9→3.0.0 升级/卸载/`/DELETEUSERDATA`）、UNVERIFIED-2（真机 mirror 流式与 40 分钟真机稳定性）、UNVERIFIED-3（发布后更新检查/下载链端到端；真实 GitHub 发布已在 07:49 核对，见 ADR-013）。证据归档于 `docs/evidence/stage10/`（`gates/`、`smoke/`、`stability/`、`upgrade-fixture/`、`verifier-report.md`、`release/`、`EVIDENCE-INDEX.md`、`scripts/`），ZIP 为 `dist/Stage10-Evidence-and-Release.zip`。 `xtask` 仍不校验依赖哈希或完整构建（阶段 9 MINOR-2/GAP-1 沿用）。

**阶段 11 实施记录（2026-12-19）**：工具链固定扩展为全原生工具链：固定 Rust `1.100.1` MSVC 沿用，版本唯一真源为 `rust/Cargo.toml` `[workspace.package] version`（`host/version.py` 已删），`cargo xtask verify-version` PASS（3.0.1，versionCode 77，24 literals checked）；`tools/toolchain.lock.json` 去掉 Python 块，继续固定 build-tools 34.0.0 / android-34 / R8 9.5.23 / Inno Setup 6.7.3，依赖哈希自动校验仍开放（阶段 9 MINOR-2/GAP-1 沿用）。`rust/xtask/src/build.rs` 原生实现 `cargo xtask build apk|exe|installer|all [--dry-run] [--json]`（APK 7 步：JVM tests → aapt2 compile/link → javac → D8 → `miniz_oxide` 打包（固定时间戳 1980-01-01）→ zipalign → apksigner；`exe` = `cargo build -p dx-app --release --offline` → `dist/dx-app-<ver>.exe`；`installer` = ISCC）；`rust/xtask/src/release.rs`（112,028 B）实现 `set-version`、`bump`、`release`（更新 8 文件 24 处版本字面量，版本字符串变化时 versionCode +1；git commit/tag/push 用一次性 token URL；GitHub API 经系统 `curl.exe`，token 走 stdin `--config -`；notes 无 `## 校验`/`### 校验` 时自动追加 `### 校验` 表；默认 `--noproxy *`，`DX_UPLOAD_PROXY` 切代理；token 读取顺序 `GITHUB_TOKEN` → `%USERPROFILE%\.config\droidextend\github.token` → `%LOCALAPPDATA%\DroidExtend\github.token`；git 取 `GIT_EXE` 或 PATH）；`rust/xtask/src/autorel.rs`（58,262 B）实现 `auto-release`（fmt → clippy → build all → cargo test → xtask check → verify_products；beta 三行警告与发布后 prerelease/警告行/资产 size+sha256/latest 校验）。Python 工具与测试已 `git rm`（`host/version.py`、`tools/release.py`、`tools/auto_release.py`、`android/build.py`、`android/make_icon.py`、`tests/__init__.py`、`tests/test_release_notes.py`、`tests/test_stage9_packaging.py`、`tests/test_vdd_install_cmd.py`、`tests/cursor_samples/*.bgra` 4 个），测试迁入 `rust/xtask/tests/stage9_packaging.rs`（24）与 `vdd_install_cmd.rs`（20）及 `release.rs` 单元测试（xtask 共 130 = 86 + 24 + 20）；`.github/workflows/rust.yml` 移除 Python unittest 步骤，`ci.yml` 版本守卫读 `rust/Cargo.toml`，`AGENTS.md` 重写为无 Python。门禁（缺陷修复前冻结）：`cargo fmt --all -- --check` 0、`cargo clippy --workspace --all-targets --offline -- -D warnings` 0、`cargo test --workspace --all-targets --offline` **39 套件 / 1367 passed / 0 failed / 0 ignored**、`xtask check` PASS（39 suites；1367 passed）、`xtask verify-version` PASS；运行期缺陷修复（mirror 原生分辨率、设置页复选框同步）后的真机完整测试见阶段 11 报告；修复后最终门禁为 31 套件 / 1368 passed / 0 failed / 0 ignored（发布后 CI 修复提交 `a7e9d90` 新增 1 个 CRLF 回归测试，修复前为 1367 passed）、`xtask check` PASS（39 suites / 1368 passed）、`xtask verify-version` PASS；产物与 3.0.1 发布事实以阶段 11 报告、§77.3 与 ADR-013 阶段 11 记录为准。实现基线 HEAD `9b92e4f`（工作树 34 files changed +1045/-3539）；`Rust CI` run `50436720304` 在 `9b92e4f` success（同时修复 3.0.0 发布后失败的 3 个 `stage7_cli` 测试：测试环境 locale 假设，兼容 `DX_SYSTEM_LANG=en`）。3.0.1 产物（真机缺陷修复后最终重建）：`dist/DroidExtend.apk` versionCode 77 / 3.0.1，`dist/dx-app-3.0.1.exe` 4,889,600 B / SHA256 `EC40D388…19D`，`dist/DroidExtend-Setup-3.0.1.exe` 重建；各资产最终大小与 SHA256 以阶段 11 报告与发布 notes 末尾校验表为准。独立 verifier 复验、真窗 e2e 与 3.0.1 发布事实见阶段 11 报告与 ADR-013 阶段 11 记录。

## ADR-013 预发布 / 更新语义、回滚与安装回执

**状态**：阶段 0 接受（阶段 0 冻结版本语义；阶段 9 卸载保留数据与自启清理在安装器落地、`xtask release --dry-run` 零副作用；阶段 10 3.0.0 切换默认 Rust GUI 并保留 2.4.9 安装包/tag 可回退；阶段 11 发布工具迁入 `xtask release`/`auto-release`（原生构建/版本/发布）；`dx-update` 更新链与安装回执仍未实施，为 GAP）。

**背景**：预发布版本比较存在缺陷：`ver_key` 忽略 beta 计数，`newer` 对同号不同预发布后缀双向为 True；`check_prerelease` 列表包含正式版、只取 20 条且依赖 GitHub 默认排序；`test_update` 只断言单向；`release.py --prerelease` 只设 GitHub 标记而不改版本号/文件名（M4）。更新应用还存在失败静默重启、180 秒超时继续安装、`delete_installer` 设置被忽略、按钮禁用后无提示等死路（H3、M13）。已接受默认第 11 项要求保留“包含稳定版 + 正确排序预发布计数”、支持同号多 beta、20 条上限保留但需验证；第 7 项要求卸载默认保留数据、绝不删 token 并清理自启。

**决策**：

- 版本与排序：版本号采用 `major.minor.patch[-beta.N]`；`ver_key` 纳入 beta 序号；稳定版高于同号预发布；同号多 beta 按序号排序；`newer` 保持反对称（同版本相等）；`check_prerelease` 包含稳定版并正确排序预发布；20 条上限保留，但需处理分页/排序并在测试中验证不会漏更新。
- 测试覆盖单向与双向比较、同号多 beta、稳定版与预发布混合、`check_prerelease` 列表顺序与上限；`release --prerelease` 的 GitHub 标记、版本号、文件名与渠道语义保持一致。
- 更新流程：检查、下载、验签（ADR-008）、应用、安装回执端到端可取消、可观测；失败或取消不静默重启旧版、不自动删除安装包，提供重试/回滚/手动下载；`delete_installer` 设置按配置生效；`update_dir` 与清理策略明确。
- 安装回执：字段、写入与验签要求由 ADR-008 定义；本 ADR 规定安装器写入时机、客户端读取与展示、失败/取消/回滚状态。旧 2.4.9 客户端无回执能力时仍兼容旧流程。
- 回滚与卸载：保留旧安装包与旧 exe，更新失败可重装旧版；3.0.0 切换后保留 2.4.9 安装包与 tag；卸载默认保留设置/日志，绝不删除 `github.token`，清理自启动项与 HKCU Run，自定义 `update_dir` 提示手动清理。

**理由**：版本比较是更新正确性的基础，现有实现会导致同号 beta 反复提示或漏更新；包含稳定版更符合用户预期；可取消、有回执、可回滚的更新流程直接修复 H3/M13；旧客户端兼容窗口避免更新链断裂；卸载保留数据与 token 是 H7 的直接修复。

**替代方案与否决原因**：

- **只查预发布、排除稳定版**：正式版用户看不到更新，不符合已接受默认。
- **不支持同号多个 beta**：beta 迭代只能改版本号，发布与测试成本上升。
- **沿用字符串比较或依赖 GitHub 排序**：同号 beta 与列表截断会导致乱序/漏更新。
- **更新失败自动重启旧版并删除安装包**：不可诊断、不可重试，也无法回滚。
- **卸载删除全部应用数据**：会删 token，且未清理自启项。

**影响**：`dx-update` 需重写版本比较、筛选、回执与失败状态机；`xtask` 与发布脚本需同步渠道/资产/notes 行为；安装器需写回执并调整卸载策略；README/CHANGELOG 需说明更新安全与回滚；旧客户端兼容需回归。

**验证 / 回滚**：阶段 9 跑 `test_update` 双向/同号多 beta/稳定+预发布混合与 `check_prerelease` 排序/上限测试；干净虚拟机覆盖更新成功、失败、取消、篡改、断网、旧 2.4.9 升级、旧版到新 beta、回执读取与失败重装旧版；`release --dry-run` 零副作用。失败回退上一阶段 tag 或旧 2.4.9 安装包；卸载/迁移失败保留原数据与 `.bak`。

**阶段 9 实施记录（2026-12-19）**：卸载默认保留用户数据与清理自启在安装器落地（`tools/installer/DroidExtend.iss` +152/-33：仅清 `_runtime`/`tmp`/`tools\tmp`，`RemoveAutostartEntries()` 仅 `usUninstall` 执行，升级只 `taskkill`；`/DELETEUSERDATA` 才删数据且绝不删 `github.token`，见 ADR-005 阶段 9 记录）；`xtask release --dry-run` 只打印计划零副作用；版本 bump 与预发布仍由 `auto_release`/`release.py` 执行（beta.10 目标 `3.0.0-beta.10` / versionCode 75，发布事实见开发日志 §73）。**未实现**：`dx-update` 更新链（版本比较/Release JSON/下载/验签/回执/取消/回滚仍为脚手架）、`update-receipt.json`、`check_prerelease` 排序与 20 条上限验证、真实 VM 升级/卸载演练——均留阶段 10（UNVERIFIED-4）。`v3.0.0-beta.10` 预发布已于 2026-12-19 06:28:51 发布并核对（commit `7d2bd03`、tag `v3.0.0-beta.10`、`prerelease=true`、`latest=v2.4.9`、6 资产 SHA-256 与 `dist/auto-release-3.0.0-beta.10.json` 一致）；发布不改变上述未实现项，`dx-update` 与安装回执仍留阶段 10。

**阶段 10 实施记录（2026-12-19）**：3.0.0 正式版切换为默认 Rust GUI 宿主后，2.4.9 的安装包（`DroidExtend-Setup-2.4.9.exe`）、分支与 tag 仍完整保留，可重装回退；卸载默认保留数据的语义延续阶段 9 未改；升级安装不运行旧卸载器，安装器以 `UninstallLogMode=overwrite` 丢弃旧 2.4.9 卸载日志（修复 verifier MAJOR-1，升级后卸载不再误删用户数据），并用 `[InstallDelete]` 清除旧 `_internal`/`_runtime`；防御性 `settings.json` 备份/恢复与旧自启清理见 ADR-005 阶段 10 记录。**仍未实施**：`dx-update` 更新链（版本比较/Release JSON/下载/验签/回执/取消/回滚）、`update-receipt.json`、`check_prerelease` 排序与 20 条上限验证、真实 VM 升级/卸载演练（沿用阶段 9 UNVERIFIED-4，仍为 GAP）；3.0.0 正式版发布记录：**3.0.0 发布事实（2026-12-19 07:48:42 +08 由 `tools/release.py` 完成；GitHub API 实测 07:49）**：GitHub Release [`v3.0.0`](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0)（release id `488608897`，标题 `DroidExtend 3.0.0`，`prerelease=false`、`draft=false`，`published_at` 2026-12-18T23:48:17Z = 2026-12-19 07:48:17 +08）；发布后 `/releases/latest` 实测为 `v3.0.0`（`prerelease=false`），`v2.4.9` 不再是 `latest`。发布提交 `68d2fa0091d90679fc5ad2219fe6647dec982390`（短 `68d2fa0`，标题「DroidExtend 3.0.0 — 阶段 10 正式版：默认 Rust GUI、移除 Python 运行时」，commit date 2026-12-18T23:48:06Z）；annotated tag `v3.0.0`（tag 对象 `0cb4aa4bceb672f770c5a8b590fe07188cc61fba` → commit `68d2fa0`，tagger date 2026-12-18T23:48:12Z）。6 个资产（GitHub API 返回 size 与 sha256 digest，与本地 SHA-256 逐一一致）：`DroidExtend-Setup-3.0.0.exe` 28,161,677 B / `E659456FA46AEDCFD649254C9F85F7B88AAE2AEA03E53C4F3B12A14712EA8C5F`；`DroidExtend.apk` 162,083 B / `40AE4E42FB5C86485BF5B3EFD3705542FB9A148D32227145E096800F8938FC1D`；`dx-app-3.0.0.exe` 4,880,896 B / `C384A02360055BB53185F2006E58BE9F91FE3C71FC7A5A59C652C92CA322DB77`；`Stage10-AcceptanceReport-zh.md` 77,081 B / `BE56753D25E119B226EC4E2B64B7F5AF6525710C5164832423607722C1608010`；`Stage10-AcceptanceReport-en.md` 77,542 B / `C258C76351630A9AFA79CBA13AFBF45A0467077C8B86472FB7CF2D6AAD052E92`；`Stage10-Evidence-and-Release.zip` 2,694,235 B / `BC26A2055534E44304FB554BA637131FCF2780E1DE71EAA83B7F8E46F5B4A138`。release notes 文件 `dist/notes-3.0.0.release.md` 18,995 B / `A0B6ED7377F7967C7ED1101A1A12AFFB2BDFB1FFA629D49E098BBAE072570CC1`；发布正文末尾由 `release.py` 自动追加 6 资产中文「### 校验」表（大小 + SHA-256 小写，与 API digest 一致）。**CI**：`Rust CI` run [`50413151114`](https://github.com/Blank2007/DroidExtend/actions/runs/50413151114)（head_sha `68d2fa0`，job `155544395564`）于 2026-12-19 07:51:25 +08 完成，结论 **failure**：`dx-app` 的 `stage7_cli` 集成测试 20 passed / 3 failed（`doc_bodies_report_the_running_version_and_date`、`doc_and_privacy_serve_embedded_assets`、`stop_when_idle_is_a_noop_and_quit_flag`；报错表现为并行测试间语言/日志全局状态串扰，如中文界面读到英文手册标题与英文隐私正文、`stop` 未记录预期日志），失败步骤为 job 第 6 步 `Build and run tests`，其余套件结果未在该日志核对；截至本次回填未修复、未重跑，后续处置（fix-forward 收尾提交）另记。发布后文档回填不产生新 CI run（`rust.yml` 的 `paths` 不含 README/docs/日志）；已发布的 dist 报告副本与 ZIP 是发布时副本，不再改写。

**阶段 11 实施记录（2026-12-19）**：发布工具链原生 Rust 化后，`cargo xtask release 3.0.1 --notes dist/notes-3.0.1.release.md --asset …` 与 `cargo xtask auto-release` 接管发布（`release` 仅在 notes 无 `## 校验`/`### 校验` 时自动追加校验表；保留 2.4.9 安装包与 tag 的 3.0.0 回退路径；卸载保留数据与自启清理语义沿用，自启项归属保护见 ADR-005 阶段 11 记录）。3.0.1 的发布范围除工具链迁移外，还包含真机完整测试发现并修复的 mirror 原生分辨率修复、设置页复选框状态同步修复（见 ADR-009 阶段 11 记录）以及自启项归属保护（见 ADR-005 阶段 11 记录）。3.0.1 发布事实（2026-12-19 17:52:04 +08 由 `cargo xtask release` 发布；GitHub API 实测核对）：GitHub Release [`v3.0.1`](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.1)（release id `488964569`，名称 `DroidExtend 3.0.1`，`prerelease=false`、`draft=false`，`published_at` 2026-12-19T09:52:04Z = 2026-12-19 17:52:04 +08）；发布后 `/releases/latest` 实测为 `v3.0.1`，`v2.4.9` 保留可回退但不再是 `latest`。发布提交 `0278e50e324c81adb9caa6612dc0354e50f68b56`（短 `0278e50`，标题「DroidExtend 3.0.1 — 阶段 11：工具链迁入 Rust、移除 Python 开发工具，并修复镜像分辨率与设置页状态同步」）；annotated tag `v3.0.1`（tag 对象 `7102ef1b0dce93b2fc1d57f7f132a9552b5ff6c0` → commit `0278e50`）。6 个资产（GitHub API 返回 size 与 sha256 digest，与本地 SHA-256 逐一一致）：`DroidExtend-Setup-3.0.1.exe` 28,167,575 B / `813D3ED0AD70BE81624F108FD6168FE9456E9149159C6B770443966AE53A8F41`；`DroidExtend.apk` 157,987 B / `16E12E676EA69B33A4C7F63C28EC443A7B12A7C25B4A67071AE605382900D969`；`dx-app-3.0.1.exe` 4,889,600 B / `EC40D3884C479DD7F3DC08DDF73A2E4BCFA3C3AAE911F99E03DBD6CD4F72E19D`；`Stage11-AcceptanceReport-zh.md` 88,636 B / `C58E1851AB86E299F15DC6D8DB1243467F4AF35A09BEFA05A6320527DB6B8392`；`Stage11-AcceptanceReport-en.md` 110,527 B / `DE561974002B8DC853C60140771D702603B29025EE6E7494EEC11D6AFCB830C0`；`Stage11-Evidence-and-Release.zip` 21,217,298 B / `2633D09EADBEE0325216FBB016F4E8E00E6B66BEA8F8CB71E7E5E89D993EB6DE`。发布正文 27,069 字符，末尾由 `release` 自动追加 6 资产中文「### 校验」表（与本地一致）。**CI 事实（如实记录）**：发布提交 `0278e50` 的 `Rust CI` run [`50472960871`](https://github.com/Blank2007/DroidExtend/actions/runs/50472960871)（2026-12-19 17:51:54–17:55:14 +08）结论 **failure**：fmt 与 clippy 通过，第 6 步 `cargo test --workspace --all-targets` 仅 `xtask` 的 `release::tests::set_version_same_version_does_not_bump_code_or_rewrite` 失败（xtask 85 passed / 1 failed，其余测试套件已通过）；根因是 GitHub `windows-latest` checkout 为 CRLF，`rust/xtask/src/release.rs` 的 `rewrite_version_rs` 重建 `current.is_prerelease()` 行时只保留 LF、丢掉 `\r`，导致同版本 `set_version` 误报 `changed=[rust/dx-core/src/version.rs]`；仅测试/工具代码问题，不影响已发布产物（本地 LF 工作树全绿）。修复提交 `a7e9d90ce13618a73c3e8d96f2f50b808b5efb9d`（短 `a7e9d90`，18:11:41，标题 `fix(xtask): preserve CRLF endings when rewriting version assertions`，1 文件 +27/-1：保留 LF/CRLF 并新增 CRLF fixture 回归测试），已推送；其 `Rust CI` run [`50474774336`](https://github.com/Blank2007/DroidExtend/actions/runs/50474774336)（18:11:35–18:16 +08）结论 **success**。tag `v3.0.1` 保持在 `0278e50` 不变（发布不可变），`a7e9d90` 不改变产品产物与 `dist` 快照；修复后本地门禁：fmt 0、clippy 0、`cargo test --workspace --all-targets` 31 套件 1368 passed / 0 failed / 0 ignored（`xtask` 单元 87）、`xtask check` PASS（39 suites / 1368 passed）、`xtask verify-version` PASS（3.0.1，versionCode 77，24 literals checked）；发布前门禁 1367 passed 是修复前数字（修复新增 1 个 CRLF 测试）。**独立 verifier**（`docs/evidence/stage11/verifier-report.md`，17:34 最终定稿，随 ZIP 发布版本 40,706 B / 230 行 / SHA-256 `8AEEAB040F12AD0EC7F83458996B61EF3876C7798638F73852FB2EEB909E399A`；docs 工作树版本 18:20 追加发布后附录，51,053 B / 251 行 / SHA-256 `3CB6BD60396544FA626FC4CD8E4C4E122A31B706231D540FC49593173514AC77`，不改已发布 ZIP/校验表）结论：**在本地可验证范围内 PASS（带边界）**，BLOCKER 0 / MAJOR 0；MINOR-1..6 全部关闭（MINOR-6 为发布提交 CI failure → 修复 `a7e9d90` → CI success），GAP-1/3/4 与 UNVERIFIED-2 关闭，GAP-2/5 与 UNVERIFIED-3 仍开放（真实 UAC 安装/升级/卸载；最终 Setup/exe 未在副本独立重建），UNVERIFIED-1（真实 GitHub 发布）由本次真实发布与 API 核对关闭（UNVERIFIED-4 收窄至真实 UAC）；CI 事实如实记录如上。仍未实施：`dx-update` 更新链、`update-receipt.json`、`check_prerelease` 排序与 20 条上限验证、真实 VM 升级/卸载演练（沿用阶段 9 UNVERIFIED-4）。已发布的 dist 报告副本与 ZIP 是发布时副本，不再改写。

## ADR-014 2.4.x 应用内更新到 3.x：/DIR 盘符根容错与安装目录回退

**状态**：已接受（阶段 12 已实施；两次真实 2.4.9 → 3.0.2 升级验证通过；3.0.2 已于 2026-12-19 21:52:35 +08 发布，release id `489128311`）。

**背景**：2.4.2-beta2 起的 WebUI 版 2.4.9 安装包（PyInstaller onedir）在应用内更新时，以 `host/webui/core.py` 的 `os.path.dirname(HOST)` 作为 `install_dir`。冻结后 PYZ 模块 `__file__` 位于 `_internal`，`HOST = D:\DroidExtend`，于是 `dirname(HOST) = D:\`，更新器通过 `apply_update.ps1` 以 `/DIR=D:\` 调起 Inno Setup。Inno 6.7.3 默认 `AllowRootDirectory=no`，`ValidateCustomDirEdit` 要求非 UNC 路径长度 ≥ 4（`D:\` 仅 3 字符）→ 报「您必须输入一个带驱动器盘符的完整路径，例如： C:\App 或UNC路径： \\server\share」（`msgInvalidPath`），安装器 exit 1。2.4.9 的 exe 已发布、无法修改，且该 bug 自 2.4.2-beta2 起一直存在（旧 Tk 版 `app.py` 用 `ROOT` 所以历史升级成功），因此必须在 3.x 安装器侧容错。

**决策**：

1. 不改已发布的 2.4.9 exe；在 `tools/installer/DroidExtend.iss` 的 `[Code]` 新增 `InitializeWizard` 处理（执行时机在 `TMainForm.Create` 初始化 `DirEdit` 之后、`MainForm.Install` 开头 `ValidateDirEdit` 之前，静默与交互安装均经过）。
2. 用与 Inno `ValidateCustomDirEdit` 一致的规则校验 `WizardForm.DirEdit.Text`：盘符根（`D:\`、`D:`、`d:\`）、相对路径、非法字符（`* ? < > |`）、空值等判为不可用；合法目录（含带空格、UNC、带尾反斜杠）原样保留。
3. 不可用时回退：优先从 `HKLM64`/`HKLM32` 卸载键（`{7C4E1A62-9D3B-4F58-9E21-5B7A0C3D6E14}_is1`）读 `Inno Setup: App Path` / `InstallLocation` 并再次校验，合法则用它；否则用 `{localappdata}\Programs\DroidExtend`。结果写回 `WizardForm.DirEdit.Text`，并在安装日志记录 `Ignoring unusable /DIR value "<raw>"; installing to "<dir>" instead.`。
4. 不改变 `UninstallLogMode=overwrite`、`[InstallDelete]`（清旧 `_internal`/`_runtime`）、`settings.json` 备份恢复与旧自启清理等现有升级语义；`/DIR=` 的校正只在安装器 `[Code]` 内完成，不依赖 `/LOADINF` 或交互页。
5. 回归测试固化在 `rust/xtask/tests/stage9_packaging.rs` 的 `iss_legacy_upgrade_dir` 模块（3 个测试：InitializeWizard 恢复不可用旧目录、目录校验规则与 Inno 一致、旧安装目录读卸载注册表键）；并以独立探针 ISS（`docs/evidence/stage12/probe/`，`PrivilegesRequired=lowest`、独立 AppId）复现旧版失败与热修回退两类场景。

**影响**：2.4.9（及任何同样传 `/DIR=<盘符根>` 的旧版本）用户点击应用内更新可成功升级并落回原安装目录，无需手动重装；合法 `/DIR=` 行为完全不变；安装日志多一行 `Ignoring unusable /DIR value …`。边界：若旧卸载注册表缺失且 `/DIR=` 不可用，热修安装到默认 per-user 目录而非猜测盘符根；本热修只对 3.0.2 及以后安装器生效，已发布 2.4.9 内部的缺陷无法在其自身修复。

**验证 / 回滚**：独立探针 6 场景全部符合预期：旧 ISS 无 hotfix 时 `/VERYSILENT /DIR=D:\` exit 1 且日志含 `You must enter a full path with drive letter`；热修 `/DIR=D:\` 且存在旧注册表时 exit 0 装到旧路径、无旧注册表时 exit 0 装到默认 per-user 目录；合法 `/DIR=` 两种 ISS 均 exit 0 且无 `Ignoring` 行；19/19 路径判定矩阵与 Inno 规则一致。真实升级两次（`docs/evidence/stage12/`）：19:58 早期 3.0.2 构建 20.28 s exit 0；20:40:39–20:40:43 最终冻结 `DroidExtend-Setup-3.0.2.exe`（28,164,666 B / `6E5B974FD0C3CE98CAC620EC41A9433DBA7D354A8C3B522A34E7C98C1CC14943`）以 `-Verb RunAs` `/SILENT /NORESTART /DIR=D:\` 从 2.4.9 升级，6.12 s exit 0（UAC 由用户点「是」），日志含 `Ignoring unusable /DIR value "D:\"; installing to "D:\DroidExtend" instead.`、`Will overwrite existing uninstall log`、`Installation process succeeded.`；升级后 `D:\DroidExtend\DroidExtend.exe` = 4,889,600 B / `1E177F74E205AFF89D8C79DD6FA97F04A1D4012F18419542F91F182A11E804A7`，`_internal` 已删、`settings.json` 内容一致、`unins000.dat` 533,399 → 17,961 B（旧 2.4.9 日志含 `{app}\*`/settings/DroidExtend.log/LocalAppData 全部丢弃），文件 153 → 35，升级后冒烟 9/9。回滚：改动集中在 `[Code] InitializeWizard`，移除即回到 3.0.1 安装器行为（但 2.4.9 应用内更新会继续失败）；3.0.1、3.0.0、2.4.9 安装包与 tag 均保留。限制：真实 UAC 由用户点击，非提权自动化无法独立复跑；冻结 Setup 内嵌 README 为 20:34 快照（未含最终升级/复核结论），以发布页与 docs 为准。发布：3.0.2 由 `cargo xtask release` 于 2026-12-19 21:52:35 +08 发布（GitHub Release [`v3.0.2`](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.2)，release id `489128311`，`prerelease=false`、`draft=false`，`latest=v3.0.2`；发布提交 `de34e9a`，tag `v3.0.2`，6 资产 API size/digest 与本地一致；`Rust CI` run `50495409668` success）；发布后仅回填 docs，已发布 ZIP 与 `dist/` 快照不改写（见 `docs/evidence/stage12/release/release-record.md`）。

## ADR-015 启动一次 UAC 自提权、去 PowerShell/cmd 窗口与日志两档

**状态**：已接受（阶段 13 已实施；3.1.0 已于 2026-12-20 发布）。

**背景**：用户提出三项体验问题（2026-12-20 凌晨）：① 程序启动后不自动申请管理员权限，后续每次驱动开关/重启或采集/显示操作都要再弹 UAC；② 后台频繁出现 PowerShell / cmd 黑色窗口（驱动启停脚本、reg/schtasks 自启、子进程控制台）；③ 日志混入大量鼠标绘制数据（`  [native] pointer shape:` 等启动诊断）与调试残留、带 UTC 时间与 `[INFO]/[DEBUG]` 标签，期望默认回到 2.x 的简洁输出、由用户自行选择完整日志。用户澄清（m70017）：只要求在开启软件时自动请求一次 UAC，后续不再要求。

**决策**：

1. **启动一次自提权**：`rust/dx-app/src/win.rs` 新增 `is_admin` / `ensure_elevated`（`ShellExecuteExW` `runas`，返回 `AlreadyAdmin` / `Relaunched` / `Skipped` / `Cancelled` / `Failed`）与 `--no-elevate` / `DX_NO_ELEVATE` 跳过开关；GUI 入口 `gui_launch_gate` 在 help 与单实例检查之后、创建窗口之前调用，`--fix-display` 同样走 `elevate_early`；取消或失败以原生 `MessageBoxW` 提示并以退出码 1 结束。提权后的进程会话内驱动启用/禁用/重启全部在进程内完成，不再弹 UAC。
2. **去 PowerShell / cmd 窗口**：`dx-display/src/vdd.rs` 的节点启停/重启改为直接调用系统 `pnputil.exe`（`/enable-device` `/disable-device` `/restart-device`，`CREATE_NO_WINDOW`，20 s 超时；非管理员返回 `EXIT_ADMIN_REQUIRED=2`），驱动安装/卸载仍用既有 PS 脚本但在管理员进程内隐藏执行；`reg`/`schtasks`（`gui.rs` `hidden_command`）、采集器（`dx-media`）、adb（`dx-device`）等所有子进程一律 `CREATE_NO_WINDOW`；托盘通知改 `Shell_NotifyIconW` 气泡（`dx-shell` `show_balloon`）；链接/目录打开改 `ShellExecuteW`；release 构建 `windows_subsystem = "windows"`，CLI 需要时 `AttachConsole`。
3. **日志两档**：`dx-core` 日志写入支持本地时间（`clock.rs` FFI）与运行时级别/级别前缀切换（`log.rs` 原子开关）；GUI 默认 `local_time=true, show_level=false`，简洁模式丢弃 `debug` 级与 `  [` 开头的诊断行（`[native]` 启动诊断、`pointer shape`），保留 2.x 口径的采集/解码/统计/起停行；`settings.rs` 新增 `log_verbose`（默认 false，`KNOWN_KEYS` 48，`FROZEN` 44 不变），设置页「启动与退出 → 日志」复选框 `logVerbose`（`bridge.rs` 白名单与 `app.js`），切换即时生效并持久化。`dx-shell` 内部 11 处日志降为 debug；托盘气泡通知不依赖控制台。
4. **文案与资产**：`watchdog.rs` `ACCESS_LOST_HINT`、`vdd.rs` UAC 文案改为「没有管理员权限」口径；`assets/{about,changelog,manual}_{zh,en}.txt` 与 README 中英同步到 3.1.0（删除 Python/pywebview/Tcl-Tk/PyInstaller 描述，补 3.1.0 条目与一次 UAC/无窗口/完整日志说明）。

**影响**：正常启动每次仅一次 UAC，会话内与关窗均不再弹；后台不再出现控制台/PS 窗口（`probe_native_verbose.py` 869 次采样零可见窗口）；日志从约 237 行（其中 173 行 `[native] pointer shape:`）回到约 20–40 行简洁行，需要诊断时一键切完整日志。边界：`--no-elevate` 下驱动开关不可用；管理员隐藏运行 PS 安装/卸载脚本的能力沿用；CLI 子命令仍以 UTC + `[INFO]` 写同一日志（MINOR-1，留 3.1.1）；`FileTimeToLocalFileTime` 对历史时刻跨 DST 边界可能偏差 1 小时。

**验证 / 回滚**：门禁 39 suites / 1388 passed；探针 28/28 与 34/34；全量真机 e2e 163/163；扩展屏 UAC 自提权真机 21/22（唯一失败为非提权探针 `WM_CLOSE` 被 UIPI 拦截）与用户手动关窗 5/5（`consent.exe` 全程 1 次，流中与关窗 0 次）；GUI 稳定性 1260 s / 2400 s 提前结束（4 次交互正常、存活）；独立 verifier 带条件 PASS（BLOCKER 0，MAJOR-1 已修，MINOR-1 接受，MINOR-2 误判已澄清）。回滚：改动集中在 `win.rs`、`vdd.rs`、`gui.rs`、日志与设置，`--no-elevate` 可禁用自提权；3.0.2/3.0.1/3.0.0/2.4.9 安装包、分支与 tag 保留，覆盖安装可回退。发布：3.1.0 正式版（versionCode 79）于 2026-12-20 03:10:16 +08 由 `cargo xtask release` 发布（GitHub Release [`v3.1.0`](https://github.com/Blank2007/DroidExtend/releases/tag/v3.1.0)，release id `489368747`，`prerelease=false`、`draft=false`，`latest=v3.1.0`；发布提交 `87b20ae`，tag `v3.1.0`，6 资产 API size/digest 与本地一致；`Rust CI` run `50527994026` success）；发布后仅回填 docs，已发布 ZIP 与 `dist/` 快照不改写（见 `docs/evidence/stage13/release/release-record.md`）。

## ADR-016 补齐程序内更新链与三个设备诊断工具（3.2.0）

**状态**：已接受（阶段 14 已实施；3.2.0 于 2026-12-20 16:57:16 +08 发布，release id 489853263）。

**背景**：用户反馈（2026-12-20）：在 3.0.2 点「检查更新」报「act checkUpdate 未实现: 操作 checkUpdate 在当前 Rust 宿主中尚未实现」，并要求所有历史功能像 2.x 一样完整可用。3.0/3.1 的 GUI act 分发中 `checkUpdate`、`installUpdate`、`linkspeed`、`cursorCheck`、`installUsbDriver` 五个入口仍返回 `E_UNIMPLEMENTED`；2.4.9 旧 Python 宿主已有完整实现（旧源码 `D:\probe_test\stage14\oldhost\`）。阶段 14 补齐这五项并把行为对齐 2.4.9，同时保持 3.x 的 Rust 宿主、隐藏子进程与本地时间日志约束。

**决策**：

1. **程序内更新链**：`rust/dx-update` 从脚手架变为完整实现——自研 WinHTTP FFI（不引入第三方 HTTP 依赖）查询 GitHub Releases API 并下载安装包；手动跟随重定向（最多 10 跳）并逐跳校验域名白名单；按 2.4.9 的 `ver_key` 排序选发布（`check_prerelease` 决定是否包含预发布）；下载前校验 SHA-256 为 64 位十六进制（优先 GitHub API `digest`，否则回退解析发布正文「校验」表），流式写入 `.part` 临时文件（256 KB 块、进度回调、可取消、200 MB 上限），校验 SHA-256 / 大小 / MZ / PE 头后原子改名；代理顺序为环境变量 > IE 系统代理（`WinHttpGetIEProxyConfigForCurrentUser`，不实现 PAC）> 直连；`update_dir` 保留自定义目录、环境变量展开与 `~`，不可写时回退。安装交接 `run_installer` 写入 `apply_update.ps1`（沿用 2.4.9 的模板与引号规则，隐藏启动），脚本等待当前 PID 退出（≤180 s）→ 以 `/SILENT /NORESTART /DIR=<install_dir>` 静默运行安装包 → 重启新 exe → 删除安装包/脚本 → 写 `apply_update.log`；更新退出跳过 VDD 节点禁用（保留 `release_display` / adb 清理）。
2. **更新交接与界面**：`dx-shell` 的 `HostBackend` 新增 `wants_quit` 默认方法，宿主每 50 ms 轮询，为真时 `begin_shutdown(Quit)` 走正常退出；GUI 启动约 3 秒后，若 `settings.check_updates` 开启且条款已接受则自动检查一次（含测试版按 `check_prerelease`），发现新版发托盘通知，未投屏且 `settings.update_offered` 未记录过时弹窗一次；手动检查结果走 `updMsg`（`latest` / `error`）；安装状态机 `idle` / `downloading` / `installing` / `quitting` / `error` 与旧 `app.js` 界面对接；缺少安装包时打开下载页。
3. **数据线测速（`linkspeed`）**：约 6 秒内通过 `adb reverse tcp:27199` 让手机执行 `toybox nc 127.0.0.1 27199 | wc -c` 回传统计，主机连接 `127.0.0.1:27199` 持续发送 64 KB `0x5a` 块直到 6 秒或 256 MB，再读回手机收到字节数；日志输出「链路实测: 93.24 MB/s = 745.9 Mbps（手机收到 256.0 MB / 2.7s）」与「链路 745.9 Mbps（USB 3.x 级别）→ 建议码率上限不超过 559 Mbps」（UI 探针；测速探针实测 505.4 Mbps → 379 Mbps）；码率上限 `cap = max(2, floor(mbps * 0.75))`，若当前 `bitrate_mbps` 更高则自动下调、保存并记「当前码率上限高于链路可承载，已自动下调到 N Mbps」；投屏中提示结果会偏低；使用 Winsock 前必须先 `WSAStartup`（已修复）。
4. **光标绘制检测（`cursorCheck`）**：读取 15 个系统光标（`LoadCursorW` / `GetIconInfo` / `GetDIBits` / `GetBitmapBits`），按 2.4.9 算法判定 KEEP / FIXED / DROP（底板比例 0.45 / 0.85、opaque 200 等阈值），生成 `<data_dir>/diagnostics/cursor-report-YYYYMMDD-HHMMSS.zip`（45 个形状文件 + CRLF 的 `report.txt` + `profile.json` + 最近 400 行 `log.txt`），并打开目录提示发给开发者；实测 15 光标 / 47 条目 / 45 shapes / testzip None / 报告 1,530 B。
5. **USB 驱动安装（`installUsbDriver`）**：若随包存在 `<root>/tools/usb_driver/android_winusb.inf`，隐藏调用 `pnputil /add-driver <inf> /install`；本仓库因授权原因不随包提供该驱动，此时日志输出「本程序没有随包提供 USB 驱动（授权原因），请从这里下载安装：https://developer.android.com/studio/run/win-usb」与「先试试这个：手机下拉通知栏，把「USB 用途」改成「传输文件 / MTP」…」，并打开官方 URL。1.8.7 的 `vdd_install_cmd.bat` 备用路径仍保留。
6. **版本与范围**：3.2.0 / versionCode 80（`APP_DATE=2026-12-20`）；不修改 Android Java 逻辑（仅版本号）；`STAGE` 常量保持历史值 7。

**影响**：3.0/3.1 遗留的五个 `E_UNIMPLEMENTED` 界面入口全部可用，交互与文案对齐 2.4.9；程序内更新从此端到端可用（检查 → 下载 → 校验 → 交接安装 → 退出重启 → 清理），但仍依赖 GitHub API 的 `sha256` 与发布正文校验表，代码签名与安装回执（ADR-008）仍未实施；`dx-app-3.2.0.exe` 由 3.1.0 的 4.90 MB 增至 5.45 MB。重要边界：当前用户安装的 3.0.2（如 `D:\DroidExtend`）本身没有更新实现，**必须手动安装一次 3.2.0**，之后程序内更新才可用；IE 代理不支持 PAC；`linkspeed` 需要手机具备 `toybox nc`；USB 驱动因授权不随包；`settings.json` 旧键保留。

**验证 / 回滚**：2026-12-20 最终门禁：`cargo fmt --all -- --check`、`cargo clippy --offline --workspace --all-targets -- -D warnings`、`cargo test --offline --workspace`（39 suites / 1458 passed / 0 failed / 4 ignored）、`verify-version`（3.2.0 / versionCode 80 / 24 literals）与 `DX_SYSTEM_LANG=en` 全量测试均通过；`xtask check` 未在最终轮重跑，首轮 1 项失败系 xtask TMP 隔离目录的 Low 完整性级别使 `dx-update` 安装测试挂起，属环境限制（verifier ENV-1）。最终 exe 上 GUI 自动化探针 `probe_ui_actions_final` **19/19**（自动/手动检查、光标 zip、USB 驱动文案与 URL、测速 93.24 MB/s = 745.9 Mbps → 559 Mbps 自动下调）、`probe_linkspeed_final` **8/8**（505.4 Mbps → 379 Mbps）、全量镜像 e2e **163/163**、真实更新链（3.0.9 测试构建 → 已发布 3.1.0）**27/28**（唯一 FAIL 为 3.1.0 旧构建无自动检查日志，属预期）；40 分钟稳定性按用户要求未重跑（沿用阶段 13 的 21 分钟记录）；独立 verifier 结论「带条件 PASS」（BLOCKER 0；ENV-1、MINOR-1 日志级别、MINOR-2 证据边界不阻塞）。回滚：改动集中在 `rust/dx-update`、`rust/dx-app/src/cli/{gui.rs,tools.rs}`、`rust/dx-shell` 桥接与 `app.js`；`checkUpdate` / `installUpdate` 等入口可随旧构建回退；3.1.0、3.0.2、3.0.1、3.0.0 与 2.4.9 安装包、分支与 tag 均保留，覆盖安装可回退；`settings.json` 旧键保留。

**发布**：3.2.0 正式版于 2026-12-20 16:57:16 +08 发布为 [v3.2.0](https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.0)（release id `489853263`，`prerelease=false`、`draft=false`，发布后 `latest` 指向 `v3.2.0`；发布提交 `aad2267`，annotated tag `v3.2.0`，tag 对象 `31f610ff445a11bb7d58530e86b05500f9d73bb3`）。6 个资产：`DroidExtend-Setup-3.2.0.exe` 28,322,162 B `74f1c6d5af2ca6cc2b61247bde5e62c840c4cb9a768a5d74256225c643655ff4`、`DroidExtend.apk` 157,987 B `37064405f83ad24059123363f6b09f6969de5fb9cd904ce514d164ec344fab96`、`dx-app-3.2.0.exe` 5,450,240 B `d8b829f3b6cc9d04b792749fe925ccccb63d947eca0037d23fcdaf0a13b002fb`、`Stage14-AcceptanceReport-zh.md` 43,563 B `767b9cf5313b669a99964959ab6c45b6db4df8183d0a195d9a6f92a2d2f4a13f`、`Stage14-AcceptanceReport-en.md` 47,401 B `0003bd5bf07cd16d7902559d30b9714e06291b3bd1fb53f971b87dde98f0beb3`、`Stage14-Evidence-and-Release.zip` 17,518,041 B `f20a23970ad2234f7ef19cfbfda957081ccf6d3da2aabdf011d518011a276a4d`。`Rust CI` 在发布提交 `aad2267` 上因测试依赖开发机系统光标位图失败（run `50604604707`），fix-forward 提交 `4819fd4` 后 run `50606353692` success（tag 与产物不变）。发布后两次 3.0.9→3.2.0 补测完成了发现、下载校验、交接与 UAC 弹出，但 UAC 未在 2 分钟时限内确认（Setup 退出码 2），3.2.0 安装器自身的静默安装未在真机完成；完整静默升级链由 3.0.9→3.1.0 的 27/28 覆盖。发布后仅回填 docs，`dist/` 快照与 ZIP 不改写；回填提交记录在 `docs/evidence/stage14/release/release-record.md`。

## ADR-017 窗口/托盘/文件图标、托盘后快捷方式激活与安装器目录说明（3.2.1）

**状态**：已接受（阶段 15 已实施；3.2.1 于 2026-12-20 23:07:53 +08 发布，release id `490128562`，CI run `50641673379` success）。

**背景**：用户 2026-12-20 20:39 反馈三项（m74231）：① 软件图标丢失（窗口与托盘都显示系统通用图标）；② 对安装程序安装目录是否写死、本机出现不知名目录的疑虑；③ 最小化到托盘后点快捷方式无法再次打开窗口。根因（阶段 15 探针实证）：① `dx-app` 的 exe 没有 Win32 图标资源（`ExtractIconExW` 返回 0 组），`dx-shell` 创建 tao 窗口未设窗口图标（无 `WM_SETICON`，tao 默认 `hIcon=0`），`tray.rs` 用 `LoadIconW(0, IDI_APPLICATION=32512)` 系统通用图标；`DroidExtend.ico` 仅作为文件随安装器放到 `{app}` 并被快捷方式/Setup 引用，程序本身从未加载。② 安装目录不是写死的：ISS 默认 `DefaultDirName={localappdata}\Programs\{#AppName}`，`UsePreviousAppDir=yes` 在检测到旧版本时沿用注册表（`HKLM Uninstall\{7C4E1A62-9D3B-4F58-9E21-5B7A0C3D6E14}_is1` 的 `Inno Setup: App Path`）记录的旧目录；用户自 2026-10-19 起装在 `D:\DroidExtend`，3.2.0 于 20:33 升级时复用了该目录，并未新建目录。关联问题：`[Tasks] desktopicon` 带 `checkedonce` 且 Inno 默认 `UsePreviousTasks=yes`，升级时任务被取消勾选（注册表 `Deselected Tasks: desktopicon`），2026-11-14 的旧公共桌面快捷方式（参数为空）没有刷新，导致桌面快捷方式过期（真机首轮升级 16/17 即因此失败，补 `UsePreviousTasks=no` 后 17/17）。③ 主实例以管理员身份运行（启动一次 UAC 自提权）；隐藏到托盘后，用户点快捷方式启动第二实例（非管理员）。`gui_launch_gate` 通过单实例 mutex 判定已有实例后调用旧 `activate_existing`（`FindWindowW` + `ShowWindow`）跨进程显示提权主窗，被 UIPI 拦截：`ShowWindow` 返回 0、`GetLastError=5`（ACCESS_DENIED），窗口保持隐藏，第二实例静默退出。

**决策**：

1. **窗口、托盘与文件图标**：新增 `rust/dx-shell/src/icon.rs`，以 `include_bytes!("../../../DroidExtend.ico")` 内嵌 ICO，`parse_ico` / `pick_entry` 解析 7 个 PNG 条目；`AppIcons::load` 优先读取 exe 同目录的 `DroidExtend.ico`，否则使用内嵌副本，`CreateIconFromResourceEx` 按 `SM_CXSMICON` / `SM_CXICON` 生成小/大图标，窗口创建后 `AppIcons::apply(hwnd)` 以 `WM_SETICON` 设置 `ICON_SMALL` / `ICON_BIG`；`TrayIcon::load` 取 `SM_CXSMICON`，`Drop` 时 `DestroyIcon`，仅在加载失败时回退系统通用图标。新增 `rust/dx-app/build.rs`（纯 Rust 由 `DroidExtend.ico` 生成 `.res`，含 7 个 `RT_ICON` + 1 个 `RT_GROUP_ICON`，经 `cargo:rustc-link-arg-bin=dx-app` 嵌入 exe）。`tray.rs` 去掉 `IDI_APPLICATION` / `LoadIconW`，改用 `TrayIcon`；`gui.rs` 在窗口创建后调用 `AppIcons::apply(hwnd)`；`lib.rs` 导出 `icon` 模块。
2. **托盘后快捷方式激活（不触发 UAC）**：`rust/dx-shell/src/single.rs` 新增命名自动重置事件 `Local\DroidExtend.Activate`：`ActivateSignal::create` / `wait`，`signal_existing` / `signal_existing_with_retry`（`OpenEventW` `EVENT_MODIFY_STATE` + `AllowSetForegroundWindow(ASFW_ANY)` + `SetEvent`），`activate_existing` 先发事件、失败再回退旧的 `FindWindowW` 方式；主实例监听线程等待事件并向事件循环投递 `ShellUserEvent::Activate`；`gui.rs` 收到后调用 `show_window`（`IsIconic` 则 `SW_RESTORE`，否则 `SW_SHOW` + `SetForegroundWindow` + `ui_event(Shown)`，完整日志记录 debug 行 `window shown from tray`）；第二实例先发信号再退出 0，不再触发提权/UAC。`gui_launch_gate` 使用 `instance_name()` / `activate_existing()`。
3. **安装目录说明与桌面快捷方式刷新**：安装目录不是写死的——保留 `DefaultDirName={localappdata}\Programs\{#AppName}` 与 `UsePreviousAppDir=yes`（首次安装用默认目录，检测到旧版本时沿用注册表记录的旧目录）；ISS 顶部注释说明该目录策略；`[CustomMessages]` 新增 `cn.SelectDirReuse` / `en.SelectDirReuse`（“检测到已安装的旧版本，默认沿用上一次的安装位置（记录在 Windows 的“应用和功能”里，不是写死的路径）。想装到别处请点“浏览”。”），`InitializeWizard` 中当复用的目录等于 `PreviousInstallDir()` 时把 `WizardForm.SelectDirLabel.Caption` 设为该提示（不改动用户选择的目录）。`[Setup]` 设 `UsePreviousTasks=no`（不继承旧版任务选择状态）且 `[Tasks] desktopicon` 去掉 `checkedonce`，升级时默认勾选并刷新桌面快捷方式（`{autodesktop}\DroidExtend.lnk`，参数 `gui`，图标 `{app}\DroidExtend.ico`；开始菜单项本来已带 `gui` 参数）。
4. **测试钩子与版本**：`DX_INSTANCE_SUFFIX`（单实例 mutex / 事件名后缀，测试隔离，默认无后缀）与 `DX_TEST_AUTO_QUIT_MS`（自动优雅退出，仅测试）；3.2.1 / versionCode 81（`APP_DATE=2026-12-20`）。

**影响**：窗口标题栏/任务栏、托盘与托盘溢出弹窗、exe 文件图标统一为 DroidExtend 的 D 图标，`DroidExtend.ico` 同时作为 exe 资源嵌入；隐藏到托盘后点快捷方式会由非提权第二实例唤醒已提权主实例并前置，全程不再弹 UAC；安装器在复用旧目录时向用户说明来源，升级时桌面快捷方式默认保持勾选并刷新为带 `gui` 参数的新快捷方式；`DroidExtend.ico` 成为 exe 构建输入（修改图标后需重新构建）；`dx-shell` 新增 `icon` 模块与激活事件，`DX_INSTANCE_SUFFIX` / `DX_TEST_AUTO_QUIT_MS` 仅用于测试。边界：用户所指“不知名目录”尚未确认，需请用户指出具体路径；`Local\` 命名事件仅在当前会话内有效；`DX_INSTANCE_SUFFIX` 非空时第二实例与主实例须使用相同后缀才能互相激活。

**验证 / 回滚**：`dx-shell` 单测 **57 passed / 0 failed**（含 icon 4 个、single 6 个：`activation_event_signal_wakes_the_primary`、`instance_suffix_filters_and_appends` 等）；`ExtractIconExW(dist/dx-app-3.2.1.exe, -1) = 1`，提取 big(32)/small(16) 像素与 ICO 帧一致（big RGB sha `8834d345…` == ico32，small `4aa6e027…` == ico16）；非提权探针在 21:43 构建 `4d6279d1` 上 ALL_OK（`WM_GETICON` small=`0x446005ed` big=`0x5cdc0c99`，RGBA 与 ICO 32/16 完全一致且 != 系统默认图标），截图标题栏/任务栏/固定按钮均为 D 图标，托盘溢出弹窗（UIA InvokePattern 打开「显示隐藏的图标」）首格显示 D 图标（证据 `tray2/02-overflow-open.png`、`crop-overflow.png`）；提权激活探针 **17/17**（管理员主实例 + 非管理员第二实例 `gui` 参数 → 无 UAC、窗口重新显示/前景、日志 `window shown from tray`）；非提权探针与最终 exe 上的托盘溢出复核 完成（非提权激活探针 ALL_OK：`WM_GETICON` 小/大图标 RGBA 与 ICO 16/32 帧一致且不等于系统默认图标，第二实例 0.02 s 退出 0，窗口恢复并前置；提权激活探针 17/17；托盘溢出弹窗首格为 D 图标；均为最终 exe `8789a59d…`）；安装器真机升级（`D:\DroidExtend` 3.2.0 → 3.2.1）真机升级通过（17/17；首轮未加 `UsePreviousTasks=no` 时 16/17、修复后 17/17）：3.2.0 → 3.2.1 覆盖升级，`/SILENT` 未带 `/DIR` 沿用 `D:\DroidExtend`、未新建目录，桌面快捷方式参数由空刷新为 `gui`，exe 图标资源 0→1，升级后 3.2.1 启动并干净退出；最终门禁 39 suites / 1465 passed / 0 failed / 4 ignored；fmt / clippy / tests / verify-version / EN 全绿；全量镜像 e2e **163/163**（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22；2026-12-20 22:12:53–22:19:04，最终 exe `8789a59d…`）；稳定性按用户要求未重跑（沿用阶段 13 的 1260 s / 2400 s 提前结束记录，不做 PASS 声明）。回滚：改动集中在 `rust/dx-shell/src/{icon.rs,single.rs,tray.rs,gui.rs,lib.rs}`、`rust/dx-app/build.rs`、`rust/dx-app/src/cli/gui.rs` 与 `tools/installer/DroidExtend.iss`；3.2.0、3.1.0、3.0.2、3.0.1、3.0.0 与 2.4.9 安装包、分支与 tag 保留，覆盖安装可回退；`settings.json` 旧键保留。

**发布**：3.2.1 正式版于 2026-12-20 23:07:53 +08 发布为 [v3.2.1](https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.1)（release id `490128562`，`prerelease=false`、`draft=false`，`latest` 指向 `v3.2.1`；发布提交 `63a2e82fc1f79d517f1a0df83cb95ad81e5f0055`，annotated tag `v3.2.1`，tag 对象 `0abbd32afdb72aadc319d99376f26c6dfc13327e`；正文 22,546 字符，自动追加「### 校验」表）。6 个资产：`DroidExtend-Setup-3.2.1.exe` 28,328,685 B `f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32`、`DroidExtend.apk` 157,987 B `cc5756684c433009cc57429a97f1c9072e6d594ce3646cefc7733d6b52ccc45d`、`dx-app-3.2.1.exe` 5,522,944 B `8789a59d3da8eb8241907a6133ac83aa51660f146a91d310ee5b556520a3c407`、`Stage15-AcceptanceReport-zh.md` 45,271 B `aeefffceb00ca71d01cbd5e1e90cd609c6c272f89e5fa1eae8337b0c4b4acbf1`、`Stage15-AcceptanceReport-en.md` 48,958 B `d59072f82a825e82c1d44375bc1df95bd48464b4887bdac8adb140e6466ac132`、`Stage15-Evidence-and-Release.zip` 34,644,049 B `9bd1eb2e6344f68530e7438fc2b1dbe385d4c59276af19872381a0a0ca137261`（API size/SHA-256 与本地逐一一致）。`Rust CI` run [`50641673379`](https://github.com/Blank2007/DroidExtend/actions/runs/50641673379) 一次通过（success；job `156263031851` 11 步全过），无需 fix-forward。verifier 带条件 PASS（BLOCKER 0、开放 MAJOR 0、MINOR 2、OBS 12、NIT 0；`docs/evidence/stage15/verifier-report.md` 59,793 B `238363739cf5496ffd67f38b351a56014a74dbd2fc6b71512d26b431e44b058a`）。发布后仅回填 docs，`dist/` 快照与 ZIP 不改写；回填提交 `c8f268d64169060d17cbc6820cc7099693fd32f5`，发布记录见 `docs/evidence/stage15/release/release-record.md`。

## ADR-018 跨重启禁用虚拟屏节点的启用回退与完整错误信息

**状态**：已接受（阶段 16 已实施；3.2.2 于 2026-12-21 发布，release id 490295141、CI run 50664141996 success）。

**背景**：用户 2026-12-21 01:03 贴出 3.2.1 日志（m75261）：开机自动投屏/重试失败「驱动操作没有成功：Microsoft PnP 工具」「准备拓展屏失败: vdd: 设备节点存在，但屏幕未激活」；节点 `ROOT\DISPLAY\0001` 因前一晚「退出时彻底关闭虚拟屏」（`vdd_off_mode=deep`）跨重启被禁用。根因（阶段 16 探针实证）：① 3.1.0 去 PowerShell 窗口时把 `rust/dx-display/src/vdd.rs` 的开关/重启设备节点改为纯 `pnputil`（2.4.9 与 ≤3.0.2 有 PowerShell 回退 `Enable-PnpDevice` / `Disable-PnpDevice`），而跨重启被禁用的 VDD 节点（`ConfigManagerErrorCode 22` / `CM_PROB_DISABLED`、`Present=True`）在提权下 `pnputil /enable-device` 仍返回退出码 1167「设备没有连接」；PowerShell `Enable-PnpDevice -InstanceId 'ROOT\DISPLAY\0001' -Confirm:$false` 真机验证可恢复（Status Error→OK，Problem 22→0，4.3 s）。② `pnputil` 的中文输出是 OEM 代码页（GBK/936），旧实现按 UTF-8 lossy 解码 → 乱码；GUI 用 `first_line()` 只取首个非空行 → 只剩「Microsoft PnP 工具」标题行。③ `display.rs` 的 `extend_inner` 丢弃 `ensure_on` 的错误，只报「设备节点存在，但屏幕未激活」。用户 m75339 要求「修复吧 然后那些日志开头就要点出修复了什么 详细的日志写在后面就行」→ 本版更新日志、发布说明与验收报告开头先写「修复了什么」摘要。

**决策**：

1. **`pnputil` 先行 + 隐藏 PowerShell 回退（toggle / restart）**：`rust/dx-display/src/vdd.rs`（+520 行）的 `run_capture` 收集 stdout+stderr 原始字节；新增 `run_ps_body`（`CREATE_NO_WINDOW` 隐藏窗口的 `powershell.exe -NoProfile -NonInteractive -Command`，UTF-8 输出）；新增 `run_toggle_nodes` / `run_restart_nodes`：`pnputil` 失败且不是 `UAC_CANCELLED(1223)` / `EXIT_NO_NODE(4)` 时打日志「pnputil 没能切换设备状态，改用 PowerShell 再试一次。」并回退 `toggle_ps_body` / `restart_ps_body`（按实例 ID 调用 `Enable-PnpDevice` / `Disable-PnpDevice -Confirm:$false`，校验 `Status`，失败输出 error 标记）；开关超时 30 s、重启超时 40 s；重启为禁用 + 启用 + 校验 OK；两边都失败时错误里同时保留 `pnputil` 与 PowerShell 详情。`ensure_on` 失败返回带「自动启用虚拟屏失败：…」的 message。
2. **OEM 代码页解码与去 PnP 标题**：`rust/dx-display/src/win32.rs`（+68 行）新增 `GetOEMCP` + `MultiByteToWideChar` → `oem_code_page()` / `decode_oem()`（含 GBK 字节单测）；`vdd.rs` 经 `win32::decode_oem` 按 `GetOEMCP` 解码，`clean_pnputil_output` 去掉「Microsoft PnP 工具」标题行。
3. **完整错误链路（ensure_on → display → GUI）**：`rust/dx-display/src/display.rs` 的 `extend_inner` 在 `ensure_on` 失败且状态非 Ready 时把 `ensure.message` 拼进错误 `{summary_line}；{detail}`；`rust/dx-app/src/cli/gui.rs` 的 `first_line()` 改为 `message_summary()`（合并全部非空行），驱动安装 / 卸载 / 彻底关闭 / 禁用节点失败日志输出完整原因（不再只剩「Microsoft PnP 工具」）；`APP_DATE="2026-12-21"`。
4. **安全边界与测试**：回退 PowerShell 仅在 `CREATE_NO_WINDOW` 隐藏窗口中按实例 ID 操作 VDD 节点，不显示控制台窗口，不改变启动时一次 UAC 自提权；`UAC_CANCELLED(1223)`（用户取消 UAC）与 `EXIT_NO_NODE(4)`（节点不存在）不回退；新增 7 个单测（含 fake `pnputil` / PowerShell 脚本模拟回退与双失败）；3.2.2 / versionCode 82（`APP_DATE="2026-12-21"`）；用户「日志开头先点出修复了什么」的要求写入 `assets/changelog_zh.txt` / `changelog_en.txt`（v3.2.2 条目修复摘要在前）与 `manual_zh/en.txt`（3.2.2 FAQ）。

**影响**：跨重启被禁用的 VDD 节点在 `pnputil` 返回 1167 时自动经隐藏 PowerShell 的 `Enable-PnpDevice` 恢复，「设备节点存在，但屏幕未激活」导致的自动投屏/重试失败不再复现；`pnputil` 中文输出不再乱码，GUI 错误与日志保留完整原因（双失败时含 `pnputil` 与 PowerShell 两侧详情）；启动一次 UAC、无可见控制台窗口与两档日志不变。边界：同一次开机内 `pnputil /enable-device` 直接成功，本轮真机扩展屏探针未触发回退（`fallback_used=False`），跨重启 1167 场景由另行真机验证与单测/集成测试覆盖；`vdd_off_mode=deep` 退出后节点仍会被禁用，下次启动仍走回退；回退只在 `pnputil` 失败时触发。

**验证 / 回滚**：门禁 `D:\probe_test\stage16\gates`（`run_gates.py`，2026-12-21 01:42–01:44）：fmt exit 0、clippy exit 0、`cargo test --offline --workspace` exit 0 **39 suites / 1473 passed / 0 failed / 4 ignored**、`verify-version` exit 0 `PASS (3.2.2, versionCode 82, 24 literals checked)`、`DX_SYSTEM_LANG=en` 全 workspace exit 0（39/1473/0/4；首轮曾因 clippy `dead_code` 2 处与 APK 版本未重建失败，修复后全绿）；提权扩展屏真机探针 `D:\probe_test\stage16\extend\result.json` **21/21 PASS**（2026-12-21 01:57:37–01:58:10，经 `admin_service` 提权，exe `50723fe4…`）：`pnputil /disable-device` 造禁用态（problem 22）→ 启动 `DroidExtend.exe --data-dir DATA --stream`（extend/1920x1080@60/h264_nvenc/auto_stream/close_action=quit/vdd_off_mode=deep/log_verbose）→ 自动启用节点（日志「虚拟屏已重新启用」）→ 拓展屏 `\\.\DISPLAY40 -> 1920x1080@60 at (-1920,0)` → 投屏开始 +6.5 s、native +10.0 s、首帧 +10.0 s、stats `采集 60 fps · 发送 10.0 Mbps · 手机 收 60 fps / 显示 60 fps · 16 ms`、手机截图 4,058,426 B、流中 `vdd_enabled:true, node problem 0 OK`；审计 134 样本 0 可见控制台窗口、0 新增 shell 子进程；WM_CLOSE 1.0 s exit 0「收尾完成，退出。」；deep 关闭后节点 problem 22，清理用 PS `Enable-PnpDevice` rc=0 恢复 enabled/OK；产物 `dist/dx-app-3.2.2.exe` 5,573,632 B `50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649`、`dist/DroidExtend.apk` 157,987 B `4f679f7bb6b2f418d043636079bb4e5f244eaebb8cc7f451da2735fa2de26d99`（vc82/3.2.2，已 `adb install -r` 到手机并经 `dumpsys` 确认）；全量镜像 e2e：163/163（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22；minor1 首轮 18/22 因用户真实开机自启计划任务 \DroidExtend 干扰，经 admin_service 备份并临时移除任务后重跑 22/22 并恢复任务；exe 50723fe4… + APK vc82）；3.2.1→3.2.2 静默升级真机检查：通过 20/20（最终 Setup 28,338,063 B 0b337d7b… 经 admin_service 以 /SILENT /NORESTART 覆盖 D:\DroidExtend，3.2.1→3.2.2，Setup rc=0 2.70 s；注册表、快捷方式 gui、图标资源、APK 与无新目录均核对通过）；verifier：带条件 PASS（BLOCKER 0 / MAJOR 0 / MINOR 2 / OBS 8 / NIT 0；报告 docs/evidence/stage16/verifier-report.md）；稳定性按用户要求缩短测试时间未重跑 40 分钟，如实记录不做 PASS 声明。回滚：改动集中在 `rust/dx-display/src/{vdd.rs,win32.rs,display.rs}`、`rust/dx-app/src/cli/gui.rs`、`assets/{changelog_zh.txt,changelog_en.txt,manual_zh.txt,manual_en.txt}`、`tools/installer/DroidExtend.iss` 与版本字面量；3.2.1、3.2.0、3.1.0、3.0.2、3.0.1、3.0.0 与 2.4.9 安装包、分支与 tag 保留，覆盖安装可回退；`settings.json` 旧键保留。

**发布**：3.2.2 正式版于 2026-12-21 02:36:43 +08 发布为 [v3.2.2](https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.2)（release id `490295141`，`prerelease=false`、`draft=false`，`latest` 指向 `v3.2.2`；发布提交 `18782e78e37eaababd2d1d8dc064b34ce07a2875`，annotated tag `v3.2.2`，tag 对象 `10de82c0ff034d319bfc5c7a0b1b0badb5edded9`；正文 18,220 字符，自动追加「### 校验」表 6 行）。6 个资产：`DroidExtend-Setup-3.2.2.exe` 28,338,063 B `0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697`、`DroidExtend.apk` 157,987 B `4f679f7bb6b2f418d043636079bb4e5f244eaebb8cc7f451da2735fa2de26d99`、`dx-app-3.2.2.exe` 5,573,632 B `50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649`、`Stage16-AcceptanceReport-zh.md` 42,170 B `5add093191d72eb230c1b894100db6877fba6b40ca04cbbb18dfc2c439d8a2e7`、`Stage16-AcceptanceReport-en.md` 45,220 B `50ca2a72005085ee5b60d57a39f2f80d0bf088740aa0be652a6915f51e2651d9`、`Stage16-Evidence-and-Release.zip` 21,469,394 B `b5e92a260debbdc0b63a13e9743177466e4e6e9ddc708c6715a2930d4d395742`（API size/SHA-256 与本地逐一一致）。`Rust CI` run [`50664141996`](https://github.com/Blank2007/DroidExtend/actions/runs/50664141996) 一次通过（success；job `156333349745` 11 步全过，含 `xtask check` 的 `Result: PASS - 39 suites; 1473 passed; 0 failed; 4 ignored`），无需 fix-forward。verifier 带条件 PASS（BLOCKER 0、开放 MAJOR 0、MINOR 2、OBS 8、NIT 0；`docs/evidence/stage16/verifier-report.md` 42,716 B `82fe64eb5770adb4d38e9dcc1ba7fd9bdb40ec87e728184e03a9c2bf5503d08a`）。发布后仅回填 docs，`dist/` 快照与 ZIP 不改写；回填提交 `06b761a5b6ffdecedd1388211b286acf6c160935@`，发布记录见 `docs/evidence/stage16/release/release-record.md`。

## 与 §11 十四项已接受默认的对应

| 默认项 | 摘要 | 落实位置 |
|---|---|---|
| 1 | Rust 工具链与 CI：rustup + MSVC + windows-rs/webview2-com；阶段 1 CI、阶段 9 完整构建 | ADR-012 |
| 2 | DroidCapture.exe 先冻结为 sidecar，Rust 只做编排；Rust 采集器作为阶段 5 后独立实验 | ADR-003 |
| 3 | 迁移范围：Windows 主机核心全 Rust、最终移除 Python；Android/驱动/FFmpeg/NVENC/Inno/HTML/PS/bat 保留 | ADR-009、ADR-002 |
| 4 | 标题栏：阶段 0 运行时验证 hybrid；脆弱则优先全 HTML + 系统拖动 | ADR-010 |
| 5 | 更新安全：阶段 9 内嵌签名校验，证书可用时叠加 Authenticode，含回执/失败回滚与文档更新 | ADR-008、ADR-013 |
| 6 | 管理员权限与本地端口：阶段 6/8 兼容认证；阶段 9 评估最小提权 helper | ADR-011 |
| 7 | 卸载/迁移数据：恢复旧布局迁移；卸载默认保留设置与日志，绝不删 token，清理自启，update_dir 提示清理 | ADR-005、ADR-013 |
| 8 | 性能验收：非劣 + 阶段 0 冻结阈值（p50/p90、FPS/丢帧/CPU/RSS 不劣，超过 A/A 噪声才计回归） | 不单列 ADR；写入阶段 0 基线报告与各阶段验收（ADR-001、ADR-009） |
| 9 | 审计报告入库：docs/Rust迁移深度审计报告.md 与 docs/RUST_AUDIT.en.md；本 ADR 集为阶段 0 配套文档 | 已入库；遵循 AGENTS 双语规则 |
| 10 | 测试设备与权限：现有小米平板与带虚拟屏的本机；测试前备份设置、记录 VDD 状态，驱动/重启先汇报 | 阶段 0/4/6/7 验证前提（ADR-006、ADR-010、ADR-011） |
| 11 | 预发布语义：包含稳定版 + 正确排序预发布计数；允许同号多 beta；20 条上限保留待验证 | ADR-013 |
| 12 | Android 改动边界：默认不改 Java；认证/滚动仅在必须时做且保持旧 APK 兼容；前台服务/targetSdk 单独立项 | ADR-009、ADR-004、ADR-011 |
| 13 | Windows/WebView2 支持范围：Windows 10 2004+/11 x64、系统 WebView2 Runtime；不做 ARM64/Win7 | ADR-002、ADR-012 |
| 14 | 迁移期旧版修复：只修阻塞基线与数据安全的极小改动并先汇报；旧版作为稳定 oracle | ADR-009、ADR-007 |

## 变更控制与复核

- 本文件是阶段 0 决策基线；每个 ADR 的状态变化与实施分支定案（如标题栏、脚本或原生后端、shim 或 Rust IPC、证书可用性、helper 可行性）以“修订记录”方式补充，必要时新开 ADR 取代旧项并标注被取代关系。
- 阶段门禁：阶段 0（冻结与验证）、阶段 4（VDD 真机）、阶段 5（采集决策门）、阶段 6/8（触摸认证与 Android 兼容）、阶段 7（GUI 与关闭验收）、阶段 9（签名/回执/发布链）、阶段 10（移除 Python 与切换）、阶段 11（原生构建/发版工具链与 3.0.1）、阶段 12（2.4.x 应用内更新容错与 3.0.2 热修）、阶段 13（UAC 自提权/去窗口/日志两档与 3.1.0）、阶段 14（程序内更新链/数据线测速/光标检测/USB 驱动与 3.2.0）、阶段 15（图标、托盘激活与安装器目录说明与 3.2.1）、阶段 16（跨重启虚拟屏启用回退与错误信息，3.2.2）；未通过门禁不得进入下一阶段（§9.3）。
- 证据要求：每个阶段报告必须给出实际运行的测试/基准/真机结果；未测项标注“未验证”，不得用“已编译”代替；性能数据必须附环境、哈希、链路与原始样本（§10）。
- 回滚总则：每阶段独立 tag；阶段 10 前旧 Python 主机与旧安装包始终可回退；协议保持向后兼容；配置/数据迁移前备份；VDD 驱动不卸载（§9.3）。
- 语言与格式：遵循 AGENTS，新增文档中英双语；本文与 [ADR.en.md](ADR.en.md) 内容对应，格式遵循仓库 docs 门禁（UTF-8 无 BOM、LF、无 tab、无行尾空白、标题不跳级、结尾单换行、表格列一致）。
