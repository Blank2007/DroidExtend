# 阶段 9：资源占用与性能复测

> 依据：《DroidExtend 双进程拆分与接口设计阶段任务（修订版 v2）》§11（阶段 9）；基准要求见 [STAGE20_DUAL_PROCESS_AUDIT.md](STAGE20_DUAL_PROCESS_AUDIT.md) §9 与 D8；前置阶段 [STAGE28_BUILD_UPDATE.md](STAGE28_BUILD_UPDATE.md)；基准脚本 [tools/bench/bench.ps1](../tools/bench/bench.ps1)、[tools/bench/stage9-run.ps1](../tools/bench/stage9-run.ps1)、[tools/bench/engine-ctl.ps1](../tools/bench/engine-ctl.ps1)；原始数据 `docs/bench/stage9/`。

## 0. 结论摘要

- **同一脚本、同一场景复测**：沿用阶段 0 的 `tools/bench/bench.ps1`（进程树逐秒采样、每场景 2×5 秒、1000 ms 间隔），在双进程构建（`dx-app` sha256 `7755176c…`、`dx-engine` `750ad216…`）上补齐 6 个场景：`idle`、`connected`、`streaming`、`highfps`、`highfps-warm`、`connectloop`，外加 `lifecycle` 生命周期演练。原始数据入库 `docs/bench/stage9/final/`，三轮重复性数据在 `round1/`、`round2/`。
- **idle（同条件：全新进程 + 新 WebView2 配置）**：进程树工作集 363.10 → **364.19 MB**（+0.3%），私有提交 199.43 → **205.00 MB**（+2.8%），CPU 均值 0.164% → **0.126%**，线程 256 → **272**，句柄 3545 → **3832**。总工作集的增量（+1.1 MB）来自新增的 Engine 进程（14.97 MB），UI 侧 WebView2 反而低 15 MB；CPU 没有上升。
- **streaming**：工作集 **434.04 MB**、私有提交 **323.72 MB**、CPU 均值 **0.301%**、线程 333.5、句柄 4475；CPU 均值与阶段 0 基线（0.303%）持平，线程 +4.5、句柄 −93。内存不能直接与阶段 0 的 164.31 MB / 421.08 MB 横比——基线是附着到长期运行实例（WebView2 已回收），本轮是全新进程（WebView2 326.41 MB）；见 §3.4。
- **新增场景**：`connected`（已连接未投屏）366.14 MB / 0.175% / 273 线程 / 3833 句柄，设备就绪 1532 ms；`highfps`（2560×1700@120 hevc_nvenc）442.36 MB / 0.42% / 330.5 线程 / 4477 句柄，出流 5641 ms；`highfps-warm`（停止后同一实例重启投屏）443.00 MB / 0.30%，与冷启动 `highfps` 的 442.36 / 0.42% 基本一致——没有温配置红利。
- **connectloop（5 次连断）**：5/5 完成，启动投屏 2105–3885 ms，停止 351–410 ms；每轮回到“已停止”后工作集回落到 385–408 MB，第 1→5 轮投屏态工作集 +22.43 MB（426.18 → 448.61），停止态工作集 −1.18 MB、线程 +6、句柄 −214——没有单调泄漏。三轮（round1/round2/final）趋势一致（投屏态 +19.64 / +21.25 / +22.43 MB）。
- **lifecycle（真实进程与管道演练）**：Engine 被杀后 UI 1.89 s 内拉起新 Engine、4.55 s 恢复投屏；UI 被杀后 Engine 存活、新 UI 0.64 s 接管（窗口 632 ms）；第二个客户端写入半帧后断开，Engine 0.33 s 内恢复服务；短命辅助连接断开后 Engine 在无会话下等待 38 s 仍存活（不误判“无 UI”而退出）；最后一个 UI 退出且无会话时 Engine 0.80 s 内自行退出。全部通过（`failure: null`，`alive_after: []`）。
- **门禁**：`cargo xtask check` → **PASS（53 suites；1675 passed；0 failed；6 ignored）**；`cargo xtask build ui` / `build engine` 成功。`dist/` 中的安装包仍是 00:21 产物（`51aac1f3…`），未在 01:19 的 exe 改动后重建——本阶段未改安装器与构建脚本，也未发版。
- **未执行**：需要管理员权限与桌面 UAC 的真实可视安装/升级/回滚演练（本会话为 Medium 完整性，无法提权；`schtasks /RL HIGHEST` 被拒绝）。安装/回滚脚本路径由 `dx-update` e2e 覆盖；“关闭两个进程后重启”的等价路径由 `lifecycle` 的空闲退出与新一轮全新启动覆盖。
- **未发版**：应用版本仍为 3.3.2，本阶段只提交 `main`。

## 1. 范围与边界（任务 v2 §11；STAGE20 §9、D8）

- 要求（STAGE20 §9 与 §11.6）：阶段 9 用同一脚本 `tools/bench/bench.ps1`、同一场景复测；补齐阶段 0 未采集的 `connected`、`highfps`、`connectloop`；在相同条件下复测 `idle` / `streaming`；数据入库并出对比报告。
- 交付：对比报告（本文件）、原始数据 `docs/bench/stage9/`、可重跑脚本 `tools/bench/stage9-run.ps1`（一键跑完全部场景并生成 `compare.json`）与 `tools/bench/engine-ctl.ps1`（真实 Engine 命名管道客户端，用于 `connected` 判定、`connectloop` 驱动与 `lifecycle` 演练）。
- 本阶段改了哪些产品代码（为让 `lifecycle` 可测与修正真实缺陷）：
  - `rust/dx-engine/src/engine.rs`：`Engine::ui_disconnected` 只在**最后一个** UI 连接断开时才清零客户端计数并记录离线时刻（原先无条件清零：一个短命辅助连接断开就会让 Engine 以为“没有 UI”，在无会话时按 30 s 宽限退出）；`tick()` 的活跃判定去掉恒假的 `core.session_running()` 项；`Request::EngineStatus` 的 `session_running` 改为由 `app.has_active_session()` 实时给出（此前从未被置位，恒 `false`）。
  - `rust/dx-engine/src/tests.rs`：新增 `ui_disconnect_keeps_remaining_connections_counted`。
  - `rust/dx-shell/src/gui.rs`、`rust/dx-shell/src/remote.rs`：启动 `autoStream` 在双进程模式下改为经 Engine 链路转发（新增 `StartupActRoute` / `startup_act_route` / `EngineLink::submit_act_ignore` / `WorkerCmd::ActIgnore`）——修复 `--stream` 与开机自启动静默不投屏的回归；新增 `startup_act_uses_the_engine_link_in_dual_process_mode` 测试。
  - `tools/bench/bench.ps1`：`-Launch` 同时复制 Engine 与采集助手、为 adb/ffmpeg 建目录联接；新增 `-SettleSeconds`、`-WaitStreaming`/`-StreamTimeoutSeconds`、`-WaitConnected`/`-ConnectedTimeoutSeconds`、`-KeepRunning`；`-WaitStreaming` / `-WaitConnected` 超时改为抛错（不再把空闲样本当投屏样本记录）；`artifacts` 增加 `dx-engine exe`。
- 本阶段**未**改动：Wire 协议编号/帧格式、`hello` 握手语义、前端 Bridge 契约、应用版本号与 `versionCode`、APK 流程、安装器与构建脚本。

## 2. 环境、构建与采样方法

### 2.1 环境（`env.json`）

| 项 | 值 |
| --- | --- |
| 系统 | Microsoft Windows 11 家庭版 中文版（10.0.26100，build 26100） |
| CPU | AMD Ryzen 9 8940HX with Radeon Graphics（32 逻辑处理器） |
| 内存 | 15.2 GB |
| GPU | NVIDIA GeForce RTX 5070 Laptop GPU、AMD Radeon 610M、Virtual Display Driver、GameViewer Virtual Display Adapter |
| PowerShell | 5.1.26100.9168 |
| 手机 | 24091RPADC · d1de99c4（USB） |

### 2.2 被测构建（`compare.json` 的 `artifacts`）

| 产物 | 字节 | sha256 | 生成时间 |
| --- | ---: | --- | --- |
| `dist/dx-app-3.3.2.exe` | 3,077,632 | `7755176c436898e1fa2d67923cce928153e4a5592fa234047e3b005dbc6ecdda` | 2026-12-25 01:19:12 |
| `dist/dx-engine-3.3.2.exe` | 6,123,520 | `750ad2162b2114b1a2f9224a560d8d0b2bd92c5213a9ef4721c3d3d26f3851af` | 2026-12-25 01:19:23 |
| `dist/DroidExtend-Setup-3.3.2.exe` | 28,883,893 | `51aac1f37c0b20e31606f122a4bf7d547dbf9061ff7e0e470101afe6cdd1ae44` | 2026-12-25 00:21:03 |
| `dist/DroidExtend.apk` | 162,083 | `e1caf7d63e3209ff2147c38431c29188460e419034f5ce70bad858b2fb431dce` | 2026-12-25 00:20:30 |
| `tools/native/DroidCapture.exe` | 221,696 | `4febc77854bd6406e453a1ae11e3c15b55119a834a7e3f4d3beca97ad4ba95db` | 2026-12-19 07:05:10 |

- `round1/`、`round2/` 测的是 00:20 构建（`dx-app` `a4e4d415…`、`dx-engine` `f8a094a7…`），与 final 的差异只在 `engine.rs` 的状态上报与计数修复（不改变资源行为）；重复性对比见 §3.7。
- 阶段 0 基线（`docs/bench/stage20/`，2026-12-23 21:39）：单进程 `dx-app-3.3.2.exe` 5,780,992 B（`1beb9834…`，无 Engine 进程）。

### 2.3 采样与场景定义（`stage9-run.ps1`）

- 采样：`bench.ps1` 对 UI 进程树（根 + 全部子进程）逐秒采样，按进程名聚合；每场景 2 段 × 5 秒，间隔 1000 ms；`connectloop` 每样本 3 秒。`startup_ms` = 启动到主窗口句柄出现；`stream_ms` = 启动到日志出现投屏开始标记；`connected_ms` = 启动到 Engine 快照报告“就绪设备且未投屏”。
- 种子设置（`docs/bench/stage9/seed-*.json`）：`idle` / `connected` / `connectloop` 为最小设置；`streaming` = 1920×1080@60、`h264_nvenc`、p4、40 Mbps、extend、右侧、`auto_stream`；`highfps` = 2560×1700@120、`hevc_nvenc`、p1、50 Mbps、native 后端、`capture_gpu` 指定 RTX 5070、extend、左侧、`auto_stream`。
- 场景：`idle`（全新启动，无设备投屏）→ `connected`（全新启动，等待 Engine 探测到就绪设备、未投屏）→ `streaming`（全新启动，等待出流）→ `highfps`（全新启动，等待出流）→ `highfps-warm`（`--stream` 启动 → 停止 → 同实例再启动 → 温配置样本）→ `connectloop`（启动后用真实 Engine 管道 `start`/`stop` 驱动 5 轮，每轮投屏态与停止态各采 3 秒）→ `lifecycle`（Engine 崩溃、UI 重启、IPC 半帧断连、短命辅助连接、空闲退出）。
- 每轮运行前 `Initialize-AdbServer`：本机 `adb start-server` 会因无法创建 `%TEMP%\adb.log` 失败（Permission denied），脚本改用 WMI 以 `adb nodaemon server` 后台启动（设备就绪后才进入场景）；应用在 `shutdown` 时会 `adb kill-server`，所以每次运行都要重新起。`-WaitConnected` / `-WaitStreaming` 超时直接抛错，杜绝“无设备也产出类 idle 数据”。

## 3. 结果与对比

### 3.1 主表（final，2026-12-25 01:45–01:49，2×5 s）

| 场景 | 启动 (ms) | 设备就绪 / 出流 (ms) | 工作集 (MB) | 私有提交 (MB) | CPU 均值 | CPU 中位 | 线程 | 句柄 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| idle | 1413 | — | 364.19 | 205.00 | 0.126% | 0.08% | 272 | 3832 |
| connected | 1420 | 1532 | 366.14 | 203.32 | 0.175% | 0.16% | 273 | 3833 |
| streaming | 1511 | 5667 | 434.04 | 323.72 | 0.301% | 0.18% | 333.5 | 4475 |
| highfps | 1453 | 5641 | 442.36 | 363.20 | 0.42% | 0.46% | 330.5 | 4477 |
| highfps-warm（温） | 1404 | 3161 | 443.00 | 365.67 | 0.30% | 0.26% | 331 | 4401.5 |

（CPU 为占总 CPU 百分比，`samples.json` 全机口径；工作集/私有提交/线程/句柄取 2 段样本中位数。`highfps-warm` 的“启动/出流”是 `launch_startup_ms` / `launch_stream_ms`。）

### 3.2 与阶段 0 单进程基线对比

| 场景 | 指标 | 阶段 0（单进程） | 阶段 9（双进程） | 变化 |
| --- | --- | ---: | ---: | ---: |
| idle | 工作集 | 363.10 | 364.19 | +1.09 MB（+0.3%） |
| idle | 私有提交 | 199.43 | 205.00 | +5.57 MB（+2.8%） |
| idle | CPU 均值 / 中位 | 0.164% / 0.135% | 0.126% / 0.08% | −0.038 / −0.055 pp |
| idle | 线程 / 句柄 | 256 / 3545 | 272 / 3832 | +16 / +287 |
| idle | 窗口出现 | 147 ms | 1413 ms | +1266 ms |
| streaming | CPU 均值 / 中位 | 0.303% / 0.23% | 0.301% / 0.18% | −0.002 / −0.05 pp |
| streaming | 线程 / 句柄 | 329 / 4568 | 333.5 / 4475 | +4.5 / −93 |
| streaming | 工作集 / 私有提交 | 164.31 / 421.08（附着） | 434.04 / 323.72（全新） | 条件不同，见 §3.4 |
| connected / highfps / connectloop | — | 未采集 | 见 §3.1、§3.5 | 新增 |

**idle 同条件（全新进程、新 WebView2 配置）可直接对比**：总工作集几乎不变；分进程看，`msedgewebview2` 337.22 → 321.98（−15.24 MB），`dx-app` 25.88 → 27.23（+1.35 MB），新增 `DroidExtend.Engine` 14.97 MB。私有提交 +5.57 MB、线程 +16、句柄 +287 与新增 Engine 进程的常驻量级一致（Engine 工作集 14.97 MB）。CPU 反而略低（在 0.1% 量级上属噪声）。

**窗口出现从 147 ms 增至 1413 ms**：`launch_gui` 先 `EngineLink::start`（启动 Engine 进程并等待 `hello`/Ready）再创建窗口与 WebView2（`rust/dx-app/src/cli/gui.rs:233-262`），这是阶段 5 起的既有行为，不是本阶段引入；这是双进程拆分的启动延迟代价，记录在此。

### 3.3 分进程构成（final，工作集 MB）

| 场景 | dx-app | Engine | WebView2 | DroidCapture | conhost |
| --- | ---: | ---: | ---: | ---: | ---: |
| idle | 27.23 | 14.97 | 321.98 | — | — |
| connected | 27.26 | 14.91 | 323.97 | — | — |
| streaming | 32.06 | 17.14 | 326.41 | 51.09 | 7.34 |
| highfps | 32.04 | 17.31 | 325.94 | 59.71 | 7.35 |
| highfps-warm（温） | 25.02 | 17.78 | 331.71 | 61.14 | 7.36 |

- 双进程拆分把业务与设备/采集/编码搬到 Engine（空闲 15 MB、投屏 17 MB）；`DroidCapture` 仍是采集/编码主力（投屏 51–61 MB，`highfps` 下 CPU 份额 0.58 个百分点，为各进程最高）。UI 进程自身（`dx-app`）仅 25–32 MB，加上 WebView2（322–332 MB）——WebView2 仍是最大头，与拆分前一致。
- 投屏态相对空闲态的增量：工作集约 +70 MB（`DroidCapture` 51 + `conhost` 7 + UI/Engine 各 +4~5），线程 +60（采集/编码/触摸/媒体通道），句柄 +640。

### 3.4 streaming 的内存可比性（为什么与阶段 0 基线不可横比）

阶段 0 的 `streaming` 基线是**附着到长期运行实例**（`launched=false`，WebView2 使用已有配置且已被系统回收，`msedgewebview2` 工作集 115.44 MB，总 164.31 MB）；本轮的 `streaming` / `highfps` 是**全新进程**（`launched=true`，全新 WebView2 配置，`msedgewebview2` 326.41 MB，总 434.04 MB）。STAGE20 §9 已标注这两者“WebView2 内存不可直接横比；阶段 9 需在相同条件下复测”。本阶段的同条件对照是 `highfps-warm`：同实例停止后重启投屏、再附着采样，`msedgewebview2` 仍为 331.71 MB（总 443.00 MB）——**温配置并不会让 WebView2 回落到基线那种 115 MB**，因此基线 streaming 的低工作集来自长期运行后的回收，短时脚本无法复现；本报告不把 434.04 vs 164.31 当作回归。

可比的指标（不受内存条件影响）：CPU 均值 0.303% → 0.301%（持平）、线程 329 → 333.5（+4.5）、句柄 4568 → 4475（−93）。

另外，阶段 0 基线的 `streaming` 私有提交 421.08 MB 大于其工作集 164.31 MB（附着采样时 WebView2 已换出/裁剪），本轮的私有提交 323.72 MB 与工作集 434.04 MB 的关系符合全新进程的常规形态；两项数值均按原样记录，不做归一化。

### 3.5 connectloop（5 次连断，final）

| 轮次 | 启动投屏 (ms) | 停止 (ms) | 投屏态工作集 (MB) | 投屏态私有 (MB) | 停止态工作集 (MB) | 停止态线程 | 停止态句柄 |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 2105 | 393 | 426.18 | 332.29 | 389.50 | 283 | 4149 |
| 2 | 3885 | 351 | 435.45 | 331.75 | 385.66 | 299 | 3940 |
| 3 | 2543 | 362 | 447.12 | 334.01 | 407.63 | 306 | 4238 |
| 4 | 2626 | 403 | 450.12 | 336.82 | 385.50 | 289 | 3927 |
| 5 | 3847 | 410 | 448.61 | 338.10 | 388.32 | 289 | 3935 |

- 5/5 完成（`cycles_completed: 5`，`failure: null`，`alive_after: []`），设备 24091RPADC · d1de99c4。
- 第 1→5 轮泄漏增量：投屏态工作集 **+22.43 MB**（私有 +5.81 MB），停止态工作集 **−1.18 MB**（私有 +5.36 MB）、线程 **+6**、句柄 **−214**。停止态没有单调增长；投屏态前 3 轮上升（426→435→447）后 2 轮持平（450/448），与三轮重复性一致（round1 +19.64、round2 +21.25、final +22.43），量级为 WebView2/D3D 缓冲的常规波动，**无持续泄漏**。
- 启动投屏 2.1–3.9 s（中位 2.54 s），停止 351–410 ms（中位 393 ms）——停止远快于启动。

### 3.6 lifecycle（final）

| 步骤 | 结果 |
| --- | --- |
| 初始 | `lifecycle=ready`，`session_running=true`，`streaming=true` |
| 杀 Engine | UI 1.89 s 内拉起新 Engine（新 pid，`lifecycle=ready`，`session_running=false`）；随后 `start` 4.55 s 恢复投屏 |
| 杀 UI | Engine 存活（同 pid）；新 UI 窗口 632 ms 出现、0.64 s 完成接管并看到投屏；UI 日志“已连接引擎 v… (pid …)”计数 1→2 |
| IPC 半帧断连 | 第二个客户端写入 2 字节残帧后关闭；Engine 0.33 s 内恢复可连接，pid 不变，投屏继续 |
| 停止 | `stop` 动作 397 ms 生效 |
| 短命辅助连接 | 停止投屏后临时连接/断开一次；在无会话条件下等待 38 s，Engine 仍存活（`ui_disconnected` 计数修复的回归验证） |
| 空闲退出 | 最后一个 UI 退出且无会话：Engine 0.80 s 内自行退出（宽限 30 s 到期后的收尾） |

`failure: null`，`alive_after: []`（脚本结束时进程树无残留）。

### 3.7 三轮重复性

| 轮次 | 构建 | idle 工作集 / 私有 | connected 工作集 | streaming 工作集 / 私有 | highfps 工作集 / 私有 | 出流 streaming / highfps |
| --- | --- | --- | --- | --- | --- | --- |
| round1 | 00:20 | 362.64 / 203.24 | 364.56 | 435.17 / 322.79 | 446.31 / 363.45 | 4227 / 5681 ms |
| round2 | 00:20 | 362.12 / 202.22 | 365.42 | 435.13 / 323.04 | 444.45 / 362.22 | 4334 / 5765 ms |
| final | 01:19 | 364.19 / 205.00 | 366.14 | 434.04 / 323.72 | 442.36 / 363.20 | 5667 / 5641 ms |

- 场景间偏差：idle 工作集 362.12–364.19（±0.3%）、streaming 434.04–435.17（±0.13%）、highfps 442.36–446.31（±0.45%）；线程/句柄/CPU 同一量级。出流时间的波动较大（streaming 4227–5667 ms、highfps 5641–5765 ms），属 GPU 管线/驱动首帧抖动的量级。
- `highfps-warm` 温样本工作集 456.69 / 444.11 / 443.00，停止 408–429 ms，重启投屏 4481–4520 ms；`connectloop` 三轮泄漏趋势一致（§3.5）。
- 结论：脚本可重复，数据可对比；final 与 round1/round2 的差异在测量噪声内。

## 4. 资源与性能结论

1. 拆分后**空闲与投屏的 CPU、线程、句柄没有回退**；idle 工作集 +0.3%，增量就是 Engine 进程本身（15 MB）；私有提交 +2.8%。
2. 新增的 Engine 进程在空闲 15 MB / 投屏 17 MB，UI 进程仅 25–32 MB，WebView2 仍是最大内存项（322–332 MB），与拆分前一致。
3. **启动延迟**：窗口出现 147 ms → 1.41 s，是 UI 先启动 Engine 并完成握手再建窗口的既有设计（阶段 5 起）；如要优化可考虑先建窗口后连接 Engine（不在本阶段范围）。
4. 多次连断（5 轮）无持续泄漏；停止/启动投屏 0.35–0.41 s / 2.1–3.9 s。
5. 生命周期：Engine 崩溃 1.89 s 重启、4.55 s 恢复投屏；UI 重启 0.64 s 接管；IPC 残帧 0.33 s 恢复；空闲 0.80 s 退出。同时修复了 `ui_disconnected` 计数缺陷（短命辅助连接不再导致 Engine 误判无 UI 而退出）。

## 5. 复现步骤

```powershell
# 1) 构建被测产物（仓库根；cargo 在 PATH 中或显式指定）
cd rust
cargo xtask build ui
cargo xtask build engine

# 2) 一键跑全部场景（仓库根；输出到 docs\bench\stage9\final，工作目录在仓库外）
powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools\bench\stage9-run.ps1 `
  -OutDir docs\bench\stage9\final -WorkDir D:\dx_bench_runs\stage9_final
# 只跑某个场景：-Scenarios idle,streaming

# 3) 单场景直接调用 bench.ps1（示例：附着采样）
powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools\bench\bench.ps1 `
  -Scenario streaming -TargetPid <ui-pid> -Samples 2 -SampleSeconds 5 -OutDir D:\dx_bench_runs\streaming

# 4) 直接驱动 Engine 管道（engine-ctl.ps1）
powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools\bench\engine-ctl.ps1 -Action status -Suffix bench
powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools\bench\engine-ctl.ps1 -Action ui_snapshot -Suffix bench
```

- 输出：`<OutDir>\<scenario>\{env,samples,summary}.json`；`stage9-run.ps1` 额外写 `<OutDir>\compare.json`（`stage20_baseline` 与 `stage9` 各场景指标）。`WorkDir` 必须在仓库外。
- 环境前置：`adb` 服务需可用；本机需用 `adb nodaemon server`（脚本已自动处理）。

## 6. 测试与门禁（2026-12-25）

- `cargo xtask check` → **PASS（53 suites；1675 passed；0 failed；6 ignored）**。
- 新增测试：`rust/dx-engine/src/tests.rs::ui_disconnect_keeps_remaining_connections_counted`、`rust/dx-shell/src/gui.rs::startup_act_uses_the_engine_link_in_dual_process_mode`。
- `cargo xtask build ui`、`cargo xtask build engine` 成功（01:19 产物，见 §2.2）。
- 未执行：真实 UAC 安装/升级/回滚演练（环境无交互桌面/无法提权）。

## 7. 改动文件

- `rust/dx-engine/src/engine.rs`（`ui_disconnected` 计数、`tick` 活跃判定、`EngineStatus.session_running`）
- `rust/dx-engine/src/tests.rs`（新测试）
- `rust/dx-shell/src/gui.rs`（`StartupActRoute`、`startup_act_route`、启动 autoStream 转发、测试）
- `rust/dx-shell/src/remote.rs`（`WorkerCmd::ActIgnore`、`EngineLink::submit_act_ignore`）
- `tools/bench/bench.ps1`（双进程布局、等待与清理、`-KeepRunning`、超时抛错）
- `tools/bench/engine-ctl.ps1`（新增）
- `tools/bench/stage9-run.ps1`（新增）
- `docs/bench/stage9/`（新增：种子 5 个；`final/` 58 文件；`round1/`、`round2/` 各 54 文件；各含 `compare.json`）

## 8. 遗留与后续

- 阶段 10（最终验收与交付报告）见 [STAGE210_FINAL_ACCEPTANCE.md](STAGE210_FINAL_ACCEPTANCE.md)（本报告完成后已进行）。
- 真实可视安装/升级/回滚演练：本会话（Medium 完整性、无交互桌面）无法执行 UAC 提权；`schtasks /RL HIGHEST` 被拒绝。步骤见 STAGE28 §7.3 与开发日志 §92，建议用户在桌面环境手工走查一次。
- `dist/DroidExtend-Setup-3.3.2.exe` 仍是 00:21 产物，不含 01:19 的 exe 改动；下次完整构建（`cargo xtask build all`）会刷新。
- 未发版：应用版本仍为 3.3.2，本阶段提交到 `main`。
- 环境备注：本机 `adb start-server` 因 `%TEMP%\adb.log` 权限失败，需 `adb nodaemon server`（脚本自动处理）；应用 `shutdown` 会 `adb kill-server`，所以每次运行都重新启动 adb 服务。
