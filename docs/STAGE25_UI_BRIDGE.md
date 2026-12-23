# 阶段 5：UI 进程与 Bridge 改造

> 依据：《DroidExtend 双进程拆分与接口设计阶段任务（修订版 v2）》§7；架构基线 [STAGE21_ARCHITECTURE.md](STAGE21_ARCHITECTURE.md)；协议基线 [ENGINE_PROTOCOL.md](ENGINE_PROTOCOL.md)；传输层 [STAGE23_IPC.md](STAGE23_IPC.md)；前置阶段 [STAGE24_ENGINE.md](STAGE24_ENGINE.md)。英文版：[STAGE25_UI_BRIDGE.en.md](STAGE25_UI_BRIDGE.en.md)。

## 1. 范围与边界

- `dx-app`（`DroidExtend.exe`）瘦身为 UI 启动器：保留 GUI 入口、隐藏的 `notify` 通知辅助子命令与 `--fix-display` 提权闸；其余命令行参数透明转发给 Engine。
- 业务命令行与 `GuiBackend`（原 `gui.rs` 编排）整体迁入 `dx-engine`；UI 进程不再依赖任何业务 crate（`dx-device`、`dx-display`、`dx-session`、`dx-update`、`dx-media`、`dx-input`、`dx-protocol`、`dx-ipc` 等）。
- `dx-shell` 新增远程模式：`RemoteBackend`（经 IPC 调 Engine 的 `HostBackend` 实现）与 `gui::run_remote`；JS 桥命令名（`snapshot`/`logs`/`act`/`drag`/`win`/`theme_frame`）与参数/返回结构保持不变（只增不改）。依赖改为 `dx-core` + `dx-ipc` + `dx-engine-protocol` + `serde_json`（移除 `dx-session`、`dx-update`）。
- 保留 Tao / Wry / WebView2、自定义窗口体系与现有前端页面；单实例激活仍归 UI。
- 偏差（明示）：Engine 侧的业务编排目前仍由内嵌的 `GuiBackend`（原 `gui.rs` 状态机，已迁入 `dx-engine/src/app.rs`）执行；协议域请求中阶段 4 标为 `not_migrated` 的 7 项（`session_start`/`session_stop`、`device_install_apk`/`device_install_usb_driver`、`display_fix`、`diagnostic_linkspeed`/`diagnostic_cursor_check`）保持结构化错误不变；UI 不再需要这些协议请求，而是经 `ui_act` 由 Engine 内的 `GuiBackend` 执行，不伪造结果。

## 2. 模块布局

| 文件 | 内容 |
| --- | --- |
| `rust/dx-app/src/main.rs` | UI 入口：附加父控制台后交 `dx_app::cli::run_os` |
| `rust/dx-app/src/cli/mod.rs` | `Invocation::{Gui, Notify, FixDisplay, Forward}`、`classify_for_exe`、`run_os`、`fix_display_gate` |
| `rust/dx-app/src/cli/gui.rs` | GUI 启动器：参数解析（`--minimized`/`--stream`/`--no-elevate`/`--data-dir`/`--config`/`-h`）、`implicit_gui_tokens_for_exe`、提权闸、`EngineLink::start`、`dx_shell::run_gui_remote` |
| `rust/dx-app/src/cli/forward.rs` | 查找 Engine 可执行文件（`DX_ENGINE_EXE` → 同目录 `DroidExtend.Engine.exe` → 同目录 `dx-engine.exe`）并以继承 stdio 的方式转发参数、等待、透传退出码 |
| `rust/dx-app/src/cli/notify.rs` | 隐藏 `notify --title … --body …` 通知辅助子命令（Explorer 令牌） |
| `rust/dx-app/tests/launcher.rs` | 6 个启动器分类/参数/提权闸/转发辅助测试 |
| `rust/dx-app/tests/link.rs` | 3 个真实进程场景测试（见 §8） |
| `rust/dx-shell/src/remote.rs` | `EngineState`、`EngineLaunch`、`EngineLink`（worker 线程、缓存、重连、子进程管理）、`RemoteBackend`、窗口/主题/关闭动作同步 |
| `rust/dx-shell/src/gui.rs` | 双后端窗口循环：`run_with(options, backend, remote)`、`run_remote`、`drain_remote`、`handle_ipc` 的 remote 分支、`begin_shutdown` 等待 `link.join` |
| `rust/dx-shell/src/lib.rs` | 导出 `remote::{EngineLink, EngineState}` 与 `run_gui_remote` |
| `rust/dx-engine/src/app.rs` | 原 `dx-app/src/cli/gui.rs` 的 `GuiBackend`（业务编排、桥动作实现、`Ctx`、`snapshot()`/`logs()`/`shutdown()`/`save_geometry()`）；新增 `use_settings_file`、`sync_autostart`、`ui_exe` 注入 |
| `rust/dx-engine/src/cli/**` | 原 `dx-app/src/cli.rs` 与 `tools/device/display/input/media/proto/session` 迁移；`cli/mod.rs` 不再声明 `gui`/`notify` |
| `rust/dx-engine/src/main.rs` | 双模式入口：`--pipe`/`--engine` 走守护模式（拉起 `GuiBackend` 并 `attach_app`、`use_settings_file`、`sync_autostart`、`bind_with`、`mark_ready`、`server.run`）；否则走 `dx_engine::cli::run_os` |
| `rust/dx-engine/src/engine.rs` | 新增 `ui_snapshot`/`ui_logs`/`ui_act`/`ui_event`/`ui_geometry`/`ui_boot`/`ui_shutdown` 处理、`attach_app`/`with_app`、`tick()`（检查 `wants_quit`）、`ui_connected`/`ui_disconnected`（30 s 离线宽限） |
| `rust/dx-engine/src/server.rs` | accept 前 `engine.tick()`；hello 成功后标记 UI 已连接，连接结束时标记断开 |
| `rust/dx-engine-protocol` | 新增 7 个 UI 兼容请求、2 个响应载荷、1 个事件（见 §7） |
| `rust/dx-engine/src/tests.rs` 等 | 新增 UI 请求与桥映射单元测试；原 `dx-app/tests/stage3/4/5_gap03/7_cli.rs` 迁至 `dx-engine/tests/` |

## 3. 启动与生命周期

1. `DroidExtend.exe` 分类（`cli/mod.rs`）：`gui` 或隐式 GUI 参数（无参数/`--minimized`/`--stream`/`--no-elevate`/`--data-dir`/`--config`）→ GUI 启动器；`notify` → 通知辅助；`--fix-display` → 在 UI 入口完成提权判断（`--json`/`--no-box` 不弹 UAC）后转发 Engine；其余 → 转发 Engine（继承 stdio、等待、透传退出码）。
2. GUI 启动器：解析参数 → 单实例（`dx_shell::single::SingleInstance`，已运行实例则激活其窗口后退出）→ 提权闸（`dx_core::win::ensure_elevated`，`--no-elevate` 跳过）→ `EngineLink::start`：管道名取 `dx_ipc::default_pipe_name()`（`DX_ENGINE_PIPE` 可覆盖），Engine 参数由 `build_engine_args` 生成（`--pipe <pipe> --ui-exe <当前 UI 路径>`，透传 `--data-dir`/`--config`，`--stream` → `--ui-stream`，丢弃 `--minimized`/`--no-elevate`）→ `dx_shell::run_gui_remote(options, link)`。
3. Engine 守护模式启动顺序：日志（`engine pid=<pid>`）→ 单实例 mutex → `Engine::new` 与服务初始化 → `GuiBackend::new(resolver, gui_options, headless=false)`（打开 GUI 日志、启动后台探测线程）→ `use_settings_file`（Engine 成为 `settings.json` 唯一写入者）→ `sync_autostart(Startup)`（自启动命令指向 UI exe）→ `engine.attach_app(app)` → `EngineServer::bind_with` → `mark_ready()` → `server.run()`（5 s 内等待 `wait_shutdown`）。
4. 握手与首屏（worker 线程完成）：`hello`（客户端标识 + 协议 1.0）→ `ui_boot`（外观、关闭动作、几何、语言、版本、pid）→ `ui_snapshot`；成功后状态置 Connected，并把主题/节点推给窗口。
5. 关闭（D5）：UI 退出 → 发送 `ui_shutdown{reason}` → Engine 延迟 120 ms 调 `GuiBackend::shutdown`（无投屏立即返回，有投屏按宽限收尾）→ 排空任务/取消 → `Stopping`/`Stopped` → 引擎退出。UI 侧 `EngineLink::shutdown` 等待子进程退出（≤5 s）后退出。UI 进程崩溃或被杀：服务端在连接结束时调 `ui_disconnected()`，Engine 在 30 s 宽限（`tick()` 检查 `wants_quit()`）后自行退出。
6. 单实例：UI 持有 `SingleInstance`；Engine 另持有 `InstanceGuard`（每用户互斥，后启动者让位退出 0）。

## 4. 线程模型与 IPC

- 专用 worker 线程（`EngineLink::start_launch` 启动）：负责连接/握手/事件读取、全部 IPC 请求发送、超时、重连退避、子进程启动与停止；不阻塞 UI 线程。
- UI 线程零 IPC 等待：`RemoteBackend` 的 `snapshot()`/`logs()` 读取 worker 维护的共享缓存（`LinkCache`）；`act()` 投递请求（`submit_act`）后立即返回；worker 处理完后经 tao 事件代理（`send_message` → `ShellUserEvent::Wake` → `drain_remote`）用 `WebView::evaluate_script("window.__dxResolve(...)")` 回投结果。对 JS 的 `snapshot`/`logs`/`act` 三种命令的应答结构与旧 `shim.js` 契约一致，前端无需修改。
- 关键常量：`STARTUP_WAIT` 8 s、`QUERY_TIMEOUT` 5 s、`ACT_TIMEOUT` 120 s、`SNAPSHOT_INTERVAL` 300 ms、`RECONNECT_MIN` 250 ms / `RECONNECT_MAX` 2 s、`SPAWN_RETRY` 120 ms、`CONNECT_ATTEMPT` 700 ms、`MAX_FAILED_CONNECTS` 6、`MAX_SPAWN_EXITS` 3、`EXIT_WAIT` 5 s、`EVENT_WAIT_MS` 15。
- 重连：连接断开 → `on_disconnect` 清空缓存、状态置 Reconnecting → 退避 → 若已有 Engine 在监听则直接接管（不重复拉起），否则拉起新 Engine（连续 3 次 spawn 异常退出后置 Disconnected 并给出“无法启动引擎”提示）；重新握手并刷新快照。
- 事件：worker 线程用 `next_event(Some(15 ms))` 单点消费；`EngineEvent::Ui{kind}` 适配为窗口事件（`theme_changed{data.dark}`、`quit`）或前端通知（`hidden_to_tray`、`shown`、`max_changed`）；页面不直接订阅 IPC。

## 5. 连接状态与前端

- `EngineState`：`Starting`（正在启动引擎…）、`Connected`（已连接）、`Disconnected`（引擎未启动）、`Reconnecting`（正在重连引擎…）、`Incompatible`（引擎版本不兼容），对应状态点 green/yellow/red。
- 快照缓存注入 `engine: {state, detail, epoch, lang}`；非 Connected 时覆盖 `statText`、`dot`、`streaming=false`、`busy=false`，`note` 取 `detail`。现有前端（`rust/dx-shell/web/app.js`）已消费 `statText`/`note`/`dot`，连接状态直接呈现在状态栏；未连接时用占位快照保证首屏与按钮可用。
- 重连或页面刷新后先取快照再使用；WebView 重载只重新绑定 JS 桥，IPC 连接始终由 UI 进程的 worker 线程持有，不重建、不泄漏。
- 桥动作幂等：`act` 请求经 UI 线程去重键投递，前端 `acting` 防重复点击保持不变。

## 6. 命令分派与转发

| 调用 | 行为 |
| --- | --- |
| `DroidExtend.exe`（无参数或 GUI 参数） | 启动 UI（必要时提权）→ 拉起/接管 Engine → 经 IPC 驱动窗口 |
| `DroidExtend.exe notify --title … --body …` | 隐藏辅助子命令（Explorer 令牌），不弹 UAC、不启动 GUI/Engine |
| `DroidExtend.exe --fix-display …` | 入口提权闸（`--json`/`--no-box` 不弹 UAC）→ 转发 Engine CLI |
| 其它参数（`device list`、`session …`、`--version` 等） | 透明转发给 Engine（`DX_ENGINE_EXE` → 同目录 `DroidExtend.Engine.exe` → `dx-engine.exe`），继承 stdio、等待、透传退出码；找不到 Engine 时退出码 2 并在 stderr 说明 |
| Engine 守护模式 | `--pipe <name>`（或 `--engine`）→ 守护进程；否则 `dx_engine::cli::run_os`（业务命令行） |

## 7. 协议新增（[ENGINE_PROTOCOL.md](ENGINE_PROTOCOL.md)）

- 请求 32 → 39：`ui_snapshot`、`ui_logs{since}`、`ui_act{name, payload}`、`ui_event{event, payload}`、`ui_geometry{geometry:{x,y,width,height,maximized}}`、`ui_boot`、`ui_shutdown{reason: quit|power_off}`。
- 响应 15 → 17：`ui`（`UiReply{value}`，旧桥返回载荷原样转交前端）、`ui_boot`（`UiBootReply{dark, close_action, geometry, lang, version, pid}`）。
- 事件 10 → 11：`ui`（`UiEvent{kind, data}`：`theme_changed{data.dark}`、`quit`、`hidden_to_tray`、`shown`、`max_changed{data.maximized}`）。
- 这些 `ui_*` 请求是兼容桥专用，不属于业务域接口；业务域集成仍使用 1–32 号请求。

## 8. 测试与验收

- `dx-app`：lib 23（分类、转发参数、Engine 查找、管道名覆盖、GUI 参数、提权闸）+ main 1 + `tests/launcher.rs` 6 + `tests/link.rs` 3。
- `dx-shell`：lib 33（桥契约、关闭机、主题解析、remote 状态标签/快照注入/参数转发/状态机）。
- `dx-engine`：lib 158 + main 8 + `tests/pipe.rs` 8 + `tests/stage3_cli.rs` 9 + `tests/stage4_cli.rs` 10 + `tests/stage5_gap03_cli.rs` 15 + `tests/stage7_cli.rs` 26（CLI 回归从 `dx-app` 迁入，断言数不变）。
- `tests/link.rs` 三场景（真实子进程 + 命名管道）：**Engine 未启动/不存在** → `missing_engine_executable_reports_disconnected_status`：状态 Disconnected、快照 `engine.state=="disconnected"`、`statText=="引擎未启动"`、detail 含“无法启动引擎”；**Engine 重启** → `link_restarts_the_engine_after_it_dies`：连接后被 `taskkill /F` 杀掉，观察到 Reconnecting，30 s 内自动验收新 Engine 并完成新握手（`engine_pid` 变化，退出后进程消失）；**UI 重启接管** → `link_takes_over_an_engine_that_is_already_running`：已运行的 Engine 被新 UI 接管（`engine_pid` 等于既有 PID、旧进程存活），日志桥返回 `__dxResolve(…` 载荷，退出后旧 PID 消失。
- 结果：`cargo fmt --all`（exit 0）；`cargo clippy --offline --workspace --all-targets -- -D warnings`（exit 0）；`cargo test --offline --workspace` → **51 suites / 1658 passed / 0 failed / 4 ignored**；`cargo run --offline -p xtask -- check` → PASS；`cargo run --offline -p xtask -- verify-version` → `PASS (3.3.2, versionCode 86, 27 literals checked)`。
- 测试说明：
  - 既有 e2e 163 项是历史人工/脚本清单，仓库内未保留其自动化套件；对应的 GUI 交互回归由 `dx-engine` 的 `stage7_cli`、`stage3/4/5_gap03_cli` 与 `dx-shell` 桥契约测试覆盖（`DX_SYSTEM_LANG=en` 可切换断言语言）。
  - 一次并行运行中 `dx-update` 的计时类测试 `install::tests::run_installer_waits_for_pid_runs_installer_with_args_restarts_and_cleans_up` 在 40 s 超时（需临时编译 mock 安装器）；单独复跑 3 次均约 4 s 通过，随后 `cargo xtask check` PASS，判定为并行负载下的已知偶发，与本阶段改动无关。
  - Engine 窗口测试与真实命名管道测试均使用唯一管道名与临时数据目录；`tests/link.rs` 用 `DX_ENGINE_EXE` 或工作区 `target` 目录定位 Engine 二进制作测试夹具。

## 9. 偏差与遗留

- Engine 内业务仍由 `GuiBackend`（原 `gui.rs` 状态机）执行；协议域请求 `session_start`/`session_stop`、`device_install_apk`/`device_install_usb_driver`、`display_fix`、`diagnostic_linkspeed`/`diagnostic_cursor_check` 仍返回 `not_migrated(op)`（阶段 2–4 的既定边界），后续阶段把 `GuiBackend` 的流程逐项搬入服务层后再收紧。
- 产物改名 `DroidExtend.Engine.exe`、安装器打包与独立构建命令属阶段 8；当前产物为 `dx-app.exe`（UI）与 `dx-engine.exe`（Engine），启动器按同目录查找两者。
- `dx-update` 单个计时测试在并行负载下偶发超时（flaky，非本阶段引入）。
- `open_url`/`open_dir`/外观/几何保存/窗口动作均经 `ui_*` 桥在 Engine 内执行的 `GuiBackend` 中完成，行为与阶段 5 之前一致。

## 10. 留给阶段 6/7

- 阶段 6 按 D7 结论不引入新通道：视频从 Engine 经 `adb reverse` 到手机端，不经过 IPC；UI 不展示实时预览。
- 阶段 7 在现有 `EngineLink` 之上扩展生命周期状态机：崩溃检测、重启退避、关机/注销处理、管道残留清理、PID/启动时间/版本/退出原因写入日志与诊断；`EngineState` 已具备 Connecting/Connected/Reconnecting/Disconnected/Incompatible 语义。
