> **日期**：2026-12-19
> **工作树与提交**：`D:\probe_test\droid-extend-s7merge`（分支 `stage7-merge`，HEAD `d6e7d25`，基于主树阶段 6 收尾提交 + `s7rs` 的 stage7 改动；阶段 7 改动**未提交**：10 个修改文件 + 15 个未跟踪项，见 §9）
> **目标版本**：`v3.0.0-beta.8`（预发布；`dx-core` `STAGE=7`、`STAGE_NAME="gui-app-integration"`；**尚未发布**，发布事实见 §10.3 占位 `[[RELEASE_FACTS]]`）
> **验收状态**：**PASS（阶段 7 合并树冻结边界）**——真实窗口 W1–W6 与独立壳 S1 全 PASS；合并验证 fmt/clippy 干净、`cargo test --workspace --all-targets --offline` 29 个 test result 段 1243 passed / 0 failed / 0 ignored、`tests/test_webui_stage7.py` 63 tests OK；8 个缺陷 B1–B8 已修；GAP-1 关闭；遗留为限制/UNVERIFIED/OBS（§8）
> **英文版**：[STAGE7_GUI_APP_INTEGRATION.en.md](STAGE7_GUI_APP_INTEGRATION.en.md)（并行代理撰写；若有出入以本中文版与仓库证据为准）
> **关联文档**：[阶段6-输入与触摸.md](阶段6-输入与触摸.md)、[阶段4-显示控制.md](阶段4-显示控制.md)、[阶段5-采集与媒体编排.md](阶段5-采集与媒体编排.md)、[ADR.md](ADR.md)/[ADR.en.md](ADR.en.md)、[功能兼容冻结矩阵.md](功能兼容冻结矩阵.md)、[Rust迁移深度审计报告.md](Rust迁移深度审计报告.md)
> **证据**：`docs/evidence/stage7/`：`implementation.md`（23,918 B）、`gui/report.json`（12,675 B）、`gui/screenshots/`（53 张 PNG）；原始探针目录 `D:\probe_test\stage7\dx-app-gui`、合并验证日志 `D:\probe_test\stage7-verify-tmp`

# DroidExtend 阶段 7 验收报告：GUI 与应用集成

## 1. 范围与 DoD

### 1.1 阶段目标与范围

- **目标**：以 Rust 原生窗口取代 pywebview 宿主的**第一阶段落地**——新增 `dx-shell` crate（tao 0.38 + wry 0.58 / WebView2 + 自定义协议 `dx://localhost` + 原生 DWM 标题栏 + 手写托盘 `Shell_NotifyIconW` + 单实例 + 会话 hook + 关闭状态机），在 `dx-app` 增加 `gui` 子命令并经 `HostBackend` 接入现有会话/设备/显示/媒体/输入栈，同时把 s7fe 修复版前端（`host/webui/web/*`）嵌入壳内。
- **边界（opt-in）**：`dx-app gui` 是**显式 opt-in** 的原生宿主；**beta.8 默认宿主仍是旧 pywebview `DroidExtend.exe`**，旧 `host/webui/main.py` 与 `host/session.py` 等 Python 路径未改；阶段 10 才切换默认宿主并移除 Python。
- **继承前置**：阶段 1–6 的 dx-core/dx-protocol/dx-device/dx-display/dx-media/dx-session/dx-input 全部保持冻结契约；阶段 7 只新增 `rust/dx-shell/**`、`rust/dx-app/src/cli/gui.rs`（+ `cli.rs`/`lib.rs` 路由）、`rust/dx-app/assets/`、`rust/dx-app/tests/stage7_cli.rs`、`tests/test_webui_stage7.py`、前端 s7fe 三文件与 `dx-core` 的 STAGE 常量/断言、证据目录。
- **合并来源**：`stage7-recon`（dx-shell、真实窗口/真机验证、报告 `report.json`）、`stage7-app-dev`（`dx-app` 后端与 `stage7_cli.rs`）、`stage7-frontend-dev`（s7fe 前端修复），由 lead 合并到 worktree `droid-extend-s7merge`（分支 `stage7-merge`）并做合并验证。

### 1.2 DoD 对照表

| 验收项 | 要求 | 结果 | 依据 |
| --- | --- | --- | --- |
| 原生窗口与 WebView2 | tao + wry 真实窗口、`dx://localhost` 自定义协议、CSP 正常 | 通过 | W1、S1；`gui.rs`、`assets.rs`、`shim.js` |
| 前端兼容与 s7fe 修复 | 原前端不改协议即可运行；close/ask/reset/update 等缺陷修复 | 通过 | W1–W6；63 Python tests；§7 B8 |
| 桥接契约 | 6 方法、28 act、29 set 字段、10 错误码、信封与校验 | 通过 | `bridge.rs` 13 单测 + `stage7_cli.rs` 契约表测试 |
| 未实现显式化 | 5 个 act 返回 `E_UNIMPLEMENTED` 对象，不静默失败 | 通过 | `gui.rs:2469-2473`；`unfinished_acts_report_e_unimplemented_objects`；W3 截图 `t4_check_update.png` |
| 关闭/托盘/单实例/会话 hook | askClose 取消/托进托盘/退出/15s 超时；单实例恢复；关机快速收尾 | 通过 | W2、W5、W6、S1；`close.rs` 10 单测；§4 |
| 真机全链路 | 真窗+真机 mirror 流式、触摸通道、通知、托盘继续、停止与退出清理 | 通过 | W4（x264+gdigrab） |
| 窗口几何与版本行 | 重启不漂移；关于/使用说明版本行动态 | 通过 | W5；B2、B7 |
| 测试与门禁 | fmt/clippy 干净；workspace 测试全绿；Python 前端测试全绿 | 通过 | §6：29 段 1243 passed；63 tests |
| 回退与默认宿主 | 原生壳可整体回退；beta.8 默认仍 pywebview | 通过 | §10.1；旧宿主未改 |
| 证据与文档 | 证据归档、报告、英文版、发布事实占位 | 报告完成；英文版并行；发布待回填 | §9、§10.3 |

### 1.3 明确不包含

- **不切换默认宿主**：beta.8 仍以旧 pywebview `DroidExtend.exe` 为默认；`dx-app gui` 仅 opt-in，阶段 10 才切换并移除 Python。
- **不实现在线更新**：`checkUpdate`/`installUpdate` 按 ADR-008 留阶段 9；`linkspeed`/`cursorCheck`/`installUsbDriver` 亦显式 Unimplemented。
- **不验证 extend/VDD 真机链路**：本机 MttVDD 处于 Error 且提权触发 UAC 安全桌面，extend/VDD 真机 UNVERIFIED（mirror 已真机验证；dx-display 本体阶段 4 已验）。
- **不发版**：不 commit/tag/上传；release 构建与安装器部署未在阶段 7 验证，由 auto_release 在发版时重建并验证。
- **不做阶段 8 Android 客户端握手**、阶段 9 最小提权 helper、阶段 10 默认宿主切换。

## 2. 架构与交付物

### 2.1 模块总览（合并树当前文件）

| 模块/文件 | 规模 | 职责 |
| --- | --- | --- |
| `rust/dx-shell/Cargo.toml` | 535 B | 依赖 dx-session/dx-update/dx-core/serde_json 1；Windows 专属 tao 0.38、wry 0.58 |
| `rust/dx-shell/src/lib.rs` | 4,769 B / 122 行 | `STAGE=7`、`STAGE_NAME="gui-app-integration"`、`STAGE_SUMMARY`、`WINDOW_TITLE="DroidExtend"`、`DEFAULT_WINDOW_SIZE=(1000.0,640.0)`、`MIN_WINDOW_SIZE=(880.0,600.0)`、`GuiOptions`、`ShellError`、`run_gui(options, Box<dyn HostBackend>) -> Result<i32, ShellError>` 及 re-export |
| `rust/dx-shell/src/bridge.rs` | 32,458 B / 906 行 | 信封解析、`ACT_NAMES[28]`、`SET_FIELD_NAMES[29]`、`HostBackend` trait、`dispatch_act`/`dispatch_logs`、URL/目录/字段白名单、错误码；13 单测 |
| `rust/dx-shell/src/close.rs` | 10,752 B / 290 行 | `CloseAction/CloseState/CloseDecision/CloseMachine`（`DEFAULT_ASK_TIMEOUT_MS=15_000`）；10 单测 |
| `rust/dx-shell/src/theme.rs` | 2,828 B / 81 行 | `ThemePreference{Auto,Light,Dark}`、`Appearance{dark}`、`preference_from_value` |
| `rust/dx-shell/src/assets.rs` | 3,813 B / 102 行 | `include_str!/include_bytes!` 嵌入 5 个前端资源 + `shim.js`；MIME 与 `lookup`；`INDEX_URL="dx://localhost/index.html"` |
| `rust/dx-shell/src/shim.js` | 3,019 B / 75 行 | `window.__dxNativeHost=true`；`window.pywebview.api` 6 方法→Promise；`__dxResolve(id,resp)`；`__jserror`；`body.classList.add('native-titlebar')` 后 60 ms 派发 `pywebviewready` |
| `rust/dx-shell/src/gui.rs` | 29,300 B / 788 行 | tao 窗口 + wry WebView2 + 事件循环 + IPC + `win` 动作 + 关闭状态机 + 主题 + 托盘/会话 hook 轮询 + 几何保存/恢复 |
| `rust/dx-shell/src/single.rs` | 4,501 B / 128 行 | 互斥体 `Local\DroidExtend.SingleInstance`；第二实例 `activate_existing_with_retry("DroidExtend",10)` 置前并 exit 0 |
| `rust/dx-shell/src/tray.rs` | 14,360 B / 362 行 | 手写 `Shell_NotifyIconW`（`NIF_MESSAGE\|NIF_ICON\|NIF_TIP`、`IDI_APPLICATION`）、`DroidExtendTrayWindow`、`WM_TRAY_CALLBACK=0x8001`、左键/双击显示、右键 `TrackPopupMenuEx`（显示/退出）、`NIM_ADD` 同步握手 |
| `rust/dx-shell/src/winhook.rs` | 11,911 B / 280 行 | `DroidExtendSessionHookWindow` 处理 `WM_QUERYENDSESSION`(返回 1)、`WM_ENDSESSION`、`WM_POWERBROADCAST`；`WM_DESTROY`→`PostQuitMessage` |
| `rust/dx-shell/examples/shell_smoke.rs` | 8,471 B / 197 行 | `StubBackend` 真实窗口 smoke（`DX_SMOKE_LOG/DATA/CLOSE/THEME/STREAM`，150 s watchdog） |
| `rust/dx-app/src/cli/gui.rs` | 103,258 B / 2,883 行 | `GuiBackend`：`impl HostBackend`（23 act 实现 + 5 Unimplemented）、snapshot/logs/会话/设备/显示/条款/重置/退出清理/日志轮询/`doc_value`/CLI 解析 |
| `rust/dx-app/tests/stage7_cli.rs` | 45,127 B / 1,468 行 | 后端与桥接契约测试（测试函数 27 个，含契约表、snapshot 键、set 校验、Unimplemented、doc 版本行、条款 fail-closed、URL/目录拒绝等） |
| `host/webui/web/{app.js,index.html,style.css}` | 52,607 / 5,364 / 18,684 B | s7fe 修复版前端（SHA 见 §6.3）；原生标题栏适配与 `__dxAskHost` |
| `tests/test_webui_stage7.py` | 46,062 B / 1,000 行 | 12 个测试类、63 tests（CSP、原生标题栏、绑定、日志轮询、条款、askClose、更新、重置、错误信封、旧协议、桥接契约、语法） |

### 2.2 dx-shell crate（原生壳）

- **运行模型**：`run_gui` 必须在主线程调用；启动顺序为单实例互斥体 → 会话 hook 线程 → `EventLoopBuilder::<ShellUserEvent>::with_user_event()`（后台 `dx-shell-wake` 线程每 50 ms `EventLoopProxy::send_event(Wake)`）→ 建窗（逻辑 1000×640、最小 880×600、`with_visible(!minimized)`、有保存几何则 `PhysicalSize+PhysicalPosition`）→ DWM `DwmSetWindowAttribute(hwnd, 20|19, &1, 4)` 并记日志 `window created hwnd=0x... dark=... dwm20=... dwm19=...` → `WebContext::new(data_dir)` → WebView（`with_initialization_script(SHIM_JS)`、`with_custom_protocol("dx")`、`with_url("dx://localhost/index.html")`、`with_devtools(false)`、`with_ipc_handler`）→ 日志 `webview built` → `apply_theme` → 托盘 `Tray::spawn`（成功 `tray icon ready`，失败 warn `tray unavailable: ...`）→ 启动计划。
- **协议与安全**：自定义协议 `dx:` 仅服务 5 个已知资源（`/index.html` 亦匹配 `/`、`/app.js`、`/style.css`、`/assets/donate-wechat.png`、`/assets/donate-alipay.png`），其他路径 404，响应 `Cache-Control: no-store`。必须用自定义协议：`file://` 下 WebView2 IPC 不通（spike 实测）。CSP（index.html meta）在 `dx://localhost` 下无控制台报错。
- **线程与重入**：WebView2 的 `EvaluateScript`/`ShowWindow` 会同步泵 Win32 消息并重入 tao 闭包；事件闭包全部 `try_borrow_mut/try_borrow`，`CloseRequested` 记为 `pending_close` 在下一个 Wake（≤50 ms）处理。`wry::WebView` 非 `Clone`，以 `Rc<RefCell<Option<WebView>>>` 捕获进 ipc_handler 后回填。
- **日志字面量**：`dx-shell stage 7 starting`、`window created hwnd=0x...`、`webview built`、`tray icon ready`、`tray unavailable: ...`、`shutdown requested: {reason:?}`、`window hidden to tray`、`window shown from tray`、`started minimized to tray`、`no tray icon; showing the window instead of minimizing`、`autoStream result: ...`、`message loop destroyed`；后端日志经 `shell_log(level,message)` 进入 dx-app 日志环形缓冲并由 `logs(since)` 分页返回 `[{n,t,m,tag}]`（`LOG_PAGE_MAX` 截尾）。
- **硬约束**：`run_gui` 非 Windows 返回 `ShellError::Unsupported`；eval 注入 JS 只用 ASCII 选择器/标识符（中文经 eval 曾乱码）。

### 2.3 dx-app `gui` 子命令（HostBackend 实现）

- **入口**：`dx-app gui [--minimized] [--stream] [--data-dir DIR] [--config FILE] [--help]`（`cli.rs:54` 顶层用法、`:67` 子命令表；`gui::dispatch_tokens` 路由；兼容隐藏项 `--legacy-settings`、`--log`，`GUI_VALUE_OPTIONS[4]`）。`--help` 输出 `gui_usage_text()`；错误带用法写 stderr。
- **启动**：构造 `dx_shell::GuiOptions { minimized, stream, data_dir: Some(<数据目录>\webview2), config_path }`（`gui.rs:797/800` 透传）并调用 `run_gui(options, Box::new(GuiBackend))`。
- **snapshot**：返回 23 个顶层键：`stat, statText, dot, note, device, metrics{cap,send,phone,lat}, gpu, display, driver, streaming, busy, summary, form, lang, version, date, seq, update, upd, updMsg, terms, error, ask`（`gui.rs:2378-2412`；`version=VERSION`、`date=APP_DATE="2026-12-19"`）。
- **act 分发**：28 个 `ActName` 臂中 23 个有实现——`Set`（`apply_set`）、`Start`、`Stop`、`SaveSettings`、`Log`、`TestNotify`、`SaveLog`、`Doc`、`Privacy`、`AcceptTerms`、`Answer`、`AutoStream`、`ResetSettings`、`InstallDriver`、`UninstallDriver`、`Diagnose`、`CleanupOrphans`、`VddOff`、`InstallApk`（部分经 `spawn_worker` 后台线程执行）、`OpenUrl`、`OpenDir`、`OpenDirWhich`、`Quit`；**5 个显式 Unimplemented**（§3.3）。
- **shutdown(reason)**：`PowerOff` 走 2 s 快路径——`handle.stop(2s)`、`release_display`、`prepare_power_off`、`clear_marker`，日志 `收到系统关机，正在快速收尾…`/`关机收尾完成。` 并 flush；`Quit` 停会话（`STOP_TIMEOUT`）、按 `vdd_off_mode` 深度释放显示、`stop_probe` 置位阻止异步探测继续写状态，`shutdown_done` 幂等。
- **关于/使用说明版本行（B7）**：`about_body` 与 `manual_body` 经 `replace_first_line` 用 `dx_core::VERSION` 动态替换——中文 `版本 v{VERSION}  ({APP_DATE})`、英文 `Version v{VERSION}  ({APP_DATE})`、使用说明首行 `DroidExtend 使用说明   v{VERSION}`；真窗核对见 W5。
- **GAP-1 关闭**：`UiEvent::HiddenToTray` → `handle.release_input()` → `Command::ReleaseInput` → `release_touch("控制窗口已关闭")` → `TouchServer::release` 返回当前是否有持有中的按压（`server.rs:988-999`）。`gui.rs:2709-2717` 仅在 `Ok(true)` 时记 `窗口已隐藏到托盘，触控输入已释放。`，`Ok(false)` 静默，`Err` 记错误。真机回归时手机未按压故返回 `Ok(false)`，**调用路径确实存在且执行**，不是未调用——列为 OBS-1（行为正确）。

### 2.4 前端资源（s7fe 修复版）

- 资源经 `assets.rs` `include_str!/include_bytes!` 编入 exe（`../../../host/webui/web/*`）：`index.html`、`app.js`、`style.css`、`assets/donate-wechat.png`、`assets/donate-alipay.png`，加 `shim.js`。
- `app.js`（52,607 B）：s7fe 修复 close/ask/reset/update 死路、条款 fail-closed、日志轮询、原生标题栏适配与 `__dxAskHost` MutationObserver；兼容判定三重条件 `window.__dxNativeHost` / `html.dx-native` / `body.native-titlebar`。原生标题栏启用时隐藏 `#btnMin/#btnMax/#btnClose`，由壳处理 `win(min|max|dbl|menu|close|tray)`。
- 与旧 pywebview 共存：旧宿主注入的 `window.pywebview.api` 接口被 `shim.js` 以同名 6 方法（`snapshot/logs/act/drag/win/theme_frame`）承接，页面无需改动；`pywebviewready` 事件由 shim 在 load 后 60 ms 派发。

## 3. 公共 API 与桥接契约

### 3.1 `dx-shell` 冻结公共 API

- `lib.rs` 导出：常量 `STAGE/STAGE_NAME/STAGE_SUMMARY/WINDOW_TITLE/DEFAULT_WINDOW_SIZE/MIN_WINDOW_SIZE`；`GuiOptions{minimized,stream,data_dir,config_path}`；`ShellError{Window,WebView,System,Io,Unsupported}` 及人类可读 `Display`；`run_gui`；re-export `bridge::{ActName, ActOutcome, ActReply, Appearance, BridgeError, CloseAction, HostBackend, OpenDirKind, Request, ShutdownReason, ThemePreference, UiEvent, WindowGeometry, ACT_NAMES, E_*, MAX_PAYLOAD_BYTES, SET_FIELD_NAMES}` 与 `close::{CloseDecision, CloseMachine, CloseState, DEFAULT_ASK_TIMEOUT_MS}`。模块 `assets/bridge/close/theme` 跨平台；`gui/single/tray/winhook` 仅 `cfg(windows)`。
- 纯模块（bridge/close/theme/assets）由 headless 契约测试覆盖，45 个 dx-shell 测试即此范围。

### 3.2 桥接方法、信封与错误码

- **JS→Rust**：`window.ipc.postMessage(JSON.stringify({id:u64, method, args:[...]}))`；`method ∈ {snapshot, logs, act, drag, win, theme_frame}`；载荷上限 `MAX_PAYLOAD_BYTES=65536`，超限 `E_BAD_JSON`。`__jserror` 仅记 err 日志不回包。
- **Rust→JS**：`window.__dxResolve(id, {"id":id,"ok":true,"result":...})` 或 `{"id":id,"ok":false,"code":"E_*","message":...}`；shim 将 `ok→resolve(result)`、`ok:false→reject(Error(message))`。**act 的业务失败用 resolve 的结构化对象** `{ok:false,code,message}`，不 reject。
- **错误码（10）**：`E_BAD_JSON`、`E_BAD_ARGS`、`E_UNKNOWN_METHOD`、`E_UNKNOWN_ACT`、`E_FORBIDDEN`、`E_UNIMPLEMENTED`、`E_IO`、`E_BUSY`、`E_CANCELLED`、`E_INTERNAL`。
- **方法与校验**：
  - `snapshot` → `backend.snapshot()` 原样；`logs(since:u64=0)` → 必须数组否则 `E_INTERNAL`。
  - `act(name, payload={})`：`set`（字段白名单 29 项，缺 field/value→`E_BAD_ARGS`）、`quit`（壳自己返回 true 并触发退出，**不调用 backend.act**）、`open_url`（仅允许前缀 `https://github.com/Blank2007/DroidExtend`、`https://learn.microsoft.com/microsoft-edge/webview2/`，否则 `E_FORBIDDEN`）、`open_dir`（规范化后必须在 `backend.allowed_dir_roots()` 下）、`openDir`（`which∈{root,config}`）、`doc`（`which∈{manual,changelog,about,license}`，小写归一化）、`answer`（`{id:number,ok:bool}`）、`log`（text 为 string/null）；其余 19 个交 `backend.act`。未知 act 返回 `false`（旧语义不报错）。
  - **主题联动**：`field=="theme"` 且 backend 返回 `Bool(true)` 时壳立即 `apply_theme` 并 eval `body.light`。
  - `drag` → `PostMessageW(hwnd, WM_NCLBUTTONDOWN(0x00A1), HTCAPTION(2), 0)`（旧自绘标题栏遗留，新前端不调用）。
  - `win(action)`：`min`→`ShowWindow(SW_MINIMIZE)`；`max`/`dbl`→`IsZoomed` 切换并 `ui_event(MaxChanged)`；`menu`→eval `document.getElementById('btnMenu').click()`；`close`→关闭状态机返回 `"quit"|"tray"|"ask"`；`tray`→`on_tray_chosen`+`hide_to_tray`；未知→true。
  - `theme_frame` → `apply_theme`（DWM + `body.light`）返回 true。
- IPC 解析失败回 id=0 的 `E_*` 信封；act 校验失败调 `backend.shell_log("err", msg)` 并回结构化错误。

### 3.3 28 act 与 5 个显式 Unimplemented

- **冻结顺序（`ACT_NAMES[28]`，对应 `host/webui/bridge.py`）**：`set, start, stop, save_settings, log, open_url, open_dir, quit, installDriver, uninstallDriver, diagnose, linkspeed, cursorCheck, testNotify, checkUpdate, installUpdate, saveLog, doc, cleanupOrphans, vddOff, installUsbDriver, installApk, openDir, answer, privacy, acceptTerms, autoStream, resetSettings`。
- **5 个显式 Unimplemented**（`gui.rs:2469-2473`，页面收到 `{ok:false, code:"E_UNIMPLEMENTED", unimplemented:true, message:"操作 <name> 在当前 Rust 宿主中尚未实现。"}`）：`checkUpdate`、`installUpdate`（在线更新按 **ADR-008 留阶段 9**）；`linkspeed`、`cursorCheck`、`installUsbDriver`。
- **opt-in 边界**：`dx-app gui` 不改变默认启动路径；旧 pywebview 宿主与 `host/session.py` 仍服务 beta.8 默认产品。`autoStream` 由 dx-app 实现旧 `--stream` 语义（检查开关/条款/`autoStreamWait`/手机连接/可取消）。

### 3.4 `act("set")` 字段（`SET_FIELD_NAMES[29]`，对应 `core.py:335-395`）

`res, w, h, hz, fps, bitrate, quality, posX, posY, autoStreamWait, encoder, rc, preset, backend, position, mode, theme, language, closeAction, vddOffMode, notify, drawMouse, touch, matchPhone, reinstallApk, autoStream, autostart, checkUpdates, checkPrerelease`。

### 3.5 `HostBackend` trait（`dx-shell::bridge`，由 dx-app 实现）

| 成员 | 类型/默认 | 说明 |
| --- | --- | --- |
| `snapshot(&mut self) -> Value` | 必选 | 前端状态快照（key 见 §2.3） |
| `logs(&mut self, since:u64) -> Value` | 必选 | 数组 `[{n,t,m,tag}]`，不得为其它类型 |
| `act(&mut self, name:ActName, payload:&Value) -> ActReply` | 必选 | `ActReply::{Bool(bool), Value(Value), Unimplemented(&'static str)}` |
| `shutdown(&mut self, reason:ShutdownReason)` | 必选 | `ShutdownReason::{Quit, PowerOff}` |
| `open_url/open_dir_path/open_dir_kind` | 可选，默认 false | 壳完成白名单/canonical 校验后调用 |
| `allowed_dir_roots(&self) -> Vec<PathBuf>` | 可选，默认空=全拒 | `open_dir` 路径必须在这些根下 |
| `appearance(&self) -> Appearance` | 可选，默认 `dark:false` | 当前生效主题（theme 设置 + OS/auto 解析） |
| `close_action(&self) -> CloseAction` | 可选，默认 `Ask` | `{Quit, Tray, Ask}`，`parse/as_str` |
| `saved_geometry / save_geometry(WindowGeometry)` | 可选，默认 None/空操作 | `{x:i32,y:i32,width:u32,height:u32,maximized:bool}` |
| `ui_event(&mut self, UiEvent)` | 可选，默认空操作 | `UiEvent::{HiddenToTray, Shown, ThemeChanged(bool), MaxChanged(bool)}` |
| `shell_log(&mut self, level:&str, message:&str)` | 可选，默认空操作 | 壳日志进入后端日志缓冲 |

### 3.6 前端资源与 shim

- `assets::lookup` 支持 `/index.html`（`/` 同）、`/app.js`、`/style.css`、`/assets/donate-wechat.png`、`/assets/donate-alipay.png`；MIME 依次 `text/html; charset=utf-8`、`application/javascript; charset=utf-8`、`text/css; charset=utf-8`、`image/png`。
- `shim.js`：`window.__dxNativeHost=true`；`window.pywebview.api={snapshot,logs,act,drag,win,theme_frame}` 各返回 Promise；`window.__dxResolve(id,resp)` 按 `ok` resolve/reject；`window.addEventListener('error',...)` 报 `__jserror`；load 后 `body.classList.add('native-titlebar')` 并 60 ms 后派发原生 `pywebviewready` 事件。

## 4. 关闭、托盘、单实例与会话状态机

### 4.1 关闭状态机（`close.rs`）

- 状态：`Idle` / `Asking{since_ms}`（单例，15,000 ms 超时）/ 关停完成态；动作 `CloseAction::{Quit, Tray, Ask}`；决策 `CloseDecision` 驱动壳执行。
- 迁移：`on_close_request(now_ms, action)`：`Ask` 且空闲→进入 `Asking` 并 eval `window.askClose()`；`Asking` 中重复请求→`Ignore` 不叠加；`Quit`→`begin_shutdown(Quit)`；`Tray`→`hide_to_tray`；`on_ask_timeout`→收进托盘（或按实现转 `hide_to_tray`）；`on_quit_chosen`→`begin_shutdown(Quit)`；`on_tray_chosen`→先进 `Idle` 再 `hide_to_tray`（防双隐藏）；`on_ask_cancelled`（B1）→复位 `Idle` 可再次询问；`finish` 终态。
- 前端按钮：`askClose` 的「退出」→ `act("quit")`（壳处理，不调 backend.act）；「收进托盘」→ `win("tray")`；「取消」→ `answer{ok:false}`/`on_ask_cancelled`。
- 单测 10 个：`quit_action_shuts_down_once`、`tray_action_hides_without_changing_state`、`ask_is_singleton_and_times_out_to_tray`、`ask_then_quit_runs_shutdown`、`ask_then_tray_returns_to_idle`、`quit_act_works_from_idle`、`close_request_after_deadline_falls_back_to_tray`、`cancelled_ask_returns_to_idle_and_can_ask_again`、`cancel_does_not_undo_quit_or_tray`、`parses_close_actions`。

### 4.2 启动计划、托盘与隐藏/显示

- **启动计划 `plan_startup(minimized, tray_ok, stream)`**：`minimized && tray_ok` → `ui_event(HiddenToTray)` + 日志 `started minimized to tray`（以 `with_visible(false)` 起窗，未调用 ShowWindow 隐藏）；`minimized && !tray_ok` → `ShowWindow(SW_SHOW)`+`SetForegroundWindow`+warn `no tray icon; showing the window instead of minimizing`；`stream` → `dispatch_act(backend, "autoStream", {})`（不是 `start`），日志 `autoStream result: ...`。
- **托盘**：`tray.rs` 隐藏窗口类 `DroidExtendTrayWindow`，回调消息 `WM_TRAY_CALLBACK=0x8001`；左键/双击→显示；右键→`TrackPopupMenuEx`（显示/退出）；`Tray::spawn` 以 `NIM_ADD` 同步握手成功才返回 `Ok`。
- **`hide_to_tray`**：无托盘→`begin_shutdown(Quit)`；否则 `save_geometry`→`ShowWindow(SW_HIDE)`→`visible=false`→`ui_event(HiddenToTray)`→日志 `window hidden to tray`。**`show_window`**（托盘显示/双击/菜单/第二实例）：`SW_SHOW`+`SetForegroundWindow`、`ui_event(Shown)`、日志 `window shown from tray`。
- **`begin_shutdown(reason)`**：日志 `shutdown requested: {reason:?}`→`save_geometry`→`SW_HIDE`→`tray=None`→`backend.shutdown(reason)`→置退出标志→`close.finish`→`ControlFlow::Exit`→tao `LoopDestroyed` 日志 `message loop destroyed`→`process::exit(0)`。

### 4.3 单实例

- `single.rs`：命名互斥体 `Local\DroidExtend.SingleInstance`；已有实例时 `activate_existing_with_retry("DroidExtend", 10)`（重试置前/恢复窗口）后当前进程返回 exit 0。真窗验证：第二实例 0.01–0.05 s 退出、实例 1 窗口恢复 `foreground=true`；最小化/隐藏到托盘期间同样可恢复（W2、W4）。

### 4.4 会话 hook（关机/休眠）

- `winhook.rs` 独立线程创建隐藏顶层窗口 `DroidExtendSessionHookWindow`（title `DroidExtendSessionHook`）；`WM_QUERYENDSESSION` 返回 1 并投递 `SessionEvent::QueryEndSession`；`WM_ENDSESSION(wParam=1)` 投递 `EndSession`；`WM_POWERBROADCAST` 映射 `PowerSuspend/PowerResume`；`WM_DESTROY` 调 `PostQuitMessage`（B6 修复，防线程挂起）。
- 壳收到 `EndSession` 调 `begin_shutdown(PowerOff)`；dx-app `shutdown(PowerOff)` 走 2 s 快路径并释放显示/写 marker（§2.3）。
- 验证方式：外部脚本向 hook 窗口 `SendMessageTimeoutW(WM_QUERYENDSESSION)` 得 lresult=1、`PostMessageW(WM_ENDSESSION,1,0)` 后日志出现 `shutdown requested: PowerOff`→`save_geometry`→`shutdown reason=PowerOff`→`message loop destroyed`→exit 0（S1；真实系统关机广播 UNVERIFIED）。

### 4.5 窗口几何持久化（B2 后）

- `save_geometry` 保存 **inner** 尺寸与普通态位置：非最大化用 `GetClientRect` 与 `GetWindowRect` 边框差换算；最大化用 `GetWindowPlacement.rc_normal` + `AdjustWindowRectEx(style,0,ex_style)`；宽 <400 或高 <300 或超界（dx-app `400..=8000 × 300..=6000`）忽略。恢复时 `PhysicalSize+PhysicalPosition` 并 `with_inner_size` 匹配 inner。真窗验证：`data4` 两次重启 `rect` 恒 `(320,320)-(1642,1308)=1322x988`，`window` 设置恒 `1304x941+320+320`（W5）。

### 4.6 唤醒模型（B3）

- tao 0.38 Windows 的 `ControlFlow::WaitUntil` 在空闲时不触发（计时器/用户事件只在 tao 的 WM_PAINT 等消息路径处理），会导致会话 hook 事件、托盘菜单、ask 超时均不被轮询。修复：`EventLoopBuilder::<ShellUserEvent>::with_user_event()` + 后台 `dx-shell-wake` 线程每 50 ms 发送 `ShellUserEvent::Wake`，闭包收到 Wake 或 `CloseRequested` 时轮询（关闭状态机超时、hook 事件、托盘/会话轮询），并使用 `ControlFlow::Wait`。

## 5. 真实窗口与真机回归

### 5.1 冻结候选（真窗/真机验证所用 exe）

| 项 | 值 |
| --- | --- |
| 路径 | `D:\probe_test\stage7\dx-app-gui\dx-app.exe`（探针目录，非仓库产物） |
| 大小 / mtime | 8,319,488 B / 2026-12-19 04:57:29 |
| SHA-256 | `86f667134504e79d0258cb495f0594a70b176e6a0558f6160c1c4300e4bbb56c`（parse.py `FROZEN_EXE` 05:21 复核一致） |
| 构建命令 | `cargo build -p dx-app --offline`（`CARGO_TARGET_DIR=D:\probe_test\stage7\s7rs-target`） |
| 内容 | 含 dx-shell 几何修复（B2）+ dx-app 文档版本行修复（B7）；debug profile |

### 5.2 真实窗口/真机矩阵（`report.json` `real_window_verification`）

| 编号 | 场景 | 结果 | 证据与关键事实 |
| --- | --- | --- | --- |
| W1 | 首次启动、条款模态、主界面、8 个设置页、关于/使用说明/隐私/许可、退出 | PASS | 全新 data 目录；条款「同意并继续」按新布局坐标 (969,676) 命中 → 日志 `已接受使用条款与隐私说明（第 1 版）`；主界面「投屏中/就绪」、8 导航页 `t3_page0_0..t3_page7_7`、`t5_*`；原生标题栏生效、`#btnMin/#btnMax/#btnClose` 隐藏、`body.native-titlebar` |
| W2 | 关闭/askClose：取消、收进托盘、退出、记住选择、15 s 超时 | PASS | 收进托盘→`window hidden to tray`+`IsWindowVisible=0`+进程存活；退出→`shutdown requested: Quit`+`收尾完成，退出`+exit 0；第二实例 exit 0（0.05 s）+实例 1 窗口恢复 `foreground=true`；15 s 超时自动收进托盘；取消后状态机复位（B1） |
| W3 | 设置持久化（reset/update/theme/closeAction/autoStream 等 set 字段） | PASS | 设置页控件→`settings.json` 字段变更；`resetSettings` 写回默认；`checkUpdate/installUpdate` 返回 `E_UNIMPLEMENTED` 前端显示可重试/手动下载提示（`t4_check_update.png`）；外观浅/深/跟随系统→`body.light` 切换（`t4_light/t4_dark/t3_look`，像素 (800,650)=#F5F7FA） |
| W4 | 真机流式全链路（mirror 模式，adb + 手机 App 3.0.0-beta.7，x264+gdigrab） | PASS | 点开始投屏→连接手机→更新手机 App 2.4.9(65)→3.0.0-beta.7(72)→启动编码→`gdigrab 采集已开始 1920x1080@60`/`编码器 libx264`→手机 `first frame rendered to the surface`；运行中 `set(touch)`→`触摸通道监听 127.0.0.1:27184`/触控已开启；测试通知成功；WM_CLOSE→askClose→收进托盘→采集/日志继续、第二实例恢复；停止→`触摸通道已停止`/`会话已停止`/`已停止`；退出→`已撤掉 adb 端口转发并关掉 adb 服务`/`收尾完成` |
| W5 | bug 修复回归：窗口几何漂移 + 关于/使用说明版本行 | PASS | `data4 window=1304x941+320+320`，两次重启 rect 均 `(320,320)-(1642,1308)=1322x988`（`t7k_A_main/t7k_B_main`）；关于本程序 modal 第 2 行 `版本 v3.0.0-beta.6  (2026-12-19)`（`t7m_changelog.png`，路径 关于页→关于本程序）；使用说明 reader 首行 `DroidExtend 使用说明   v3.0.0-beta.6`（`t7n_manual_modal.png`，路径 设置→使用说明→打开使用说明） |
| W6 | 干净退出与日志 | PASS | `t7z_quit.py`：WM_CLOSE→askClose→退出→进程结束（`alive=False`），日志 `shutdown requested: Quit`、`收尾完成，退出。` |
| S1 | 独立壳 `shell_smoke`（StubBackend）真实窗口 | PASS | 真实前端渲染、CSP、条款点击 `acceptTerms`、主题浅色、单实例、session hook（`WM_QUERYENDSESSION`=1 + `WM_ENDSESSION`→shutdown PowerOff）、askClose 超时隐藏到托盘、`tray icon ready`、`autoStream` act；以及 shell-smoke 目录的 smoke/session_hook/ask_timeout/ask_quit/ask_tray/theme/几何脚本 |

### 5.3 真机流式细节与已知环境限制

- 测试目录 `D:\probe_test\stage7\dx-app-gui`（data4，带 adb、`dist/DroidExtend.apk`、`tools/ffmpeg`；`settings mode=mirror encoder=libx264`）。镜像模式全链路通过；**extend/VDD 未验**：本机 MttVDD 状态 Error，点开始投屏触发 dx-display 提权 UAC（consent.exe 安全桌面），非提权会话无法点击；`ddagrab+NVIDIA nvenc` 在 AMD iGPU 采集失败属环境问题，改用 x264+gdigrab 验证成功。
- 自动化点击注意：`SetForegroundWindow` 常被系统拒绝导致窗口遮挡/坐标偏移；脚本先 `SetWindowPos(HWND_TOPMOST, SWP_NOMOVE\|SWP_NOSIZE\|SWP_SHOWWINDOW)`+`BringWindowToTop`+`SetForegroundWindow` 再点击，坐标相对窗口左上角（含标题栏，DPI-aware）。
- 真机上 adb server 重启会弹 Windows 防火墙对话框（公共/专用网络访问 adb.exe），可能遮挡自动化点击，属环境行为非应用缺陷。
- 本机为 Windows 单屏 2560×1600、125% 缩放；WebView2 Runtime 已装 159.0.4402.55。

### 5.4 截图索引（`docs/evidence/stage7/gui/screenshots/`，53 张 PNG）

| 组 | 文件 | 数量 |
| --- | --- | --- |
| 壳级探针 | `app_terms.png`、`app_main.png`、`app_askclose.png` | 3 |
| W1 首次启动/条款 | `t1_terms.png`、`t1_main.png`、`t1_askclose.png`、`t1_restored.png`、`t2_terms.png`、`t2_main.png`、`t2_settings.png` | 7 |
| W1 设置 8 页/关于 | `t3_page0_0.png` … `t3_page7_7.png`、`t3_about.png`、`t3_look.png` | 10 |
| W3 主题/更新/自启 | `t4_light.png`、`t4_dark.png`、`t4_about_prog.png`、`t4_auto.png`、`t4_check_update.png`、`t5_about_bottom.png`、`t5_manual.png`、`t5_privacy.png` | 8 |
| W2 askClose 流程 | `t6_ask.png`、`t6_ask2.png`、`t6_cancel.png`、`t6_restored.png`、`t7k_A_ask.png`、`t7k_B_ask.png`、`t7z_askclose.png` | 7 |
| W4 真机流式 | `t7b_start1.png`、`t7b_start2.png`、`t7b_streaming.png`、`t7b_after_update.png`、`t7b_main.png`、`t7d_stream.png`、`t7f_main_after.png`、`t7f_notify.png`、`t7g_ask_stream.png`、`t7g_restored_stream.png`、`t7h_ask_quit.png`、`t7h_stopped.png`、`t7j_stream.png`、`t7l_about_modal.png`、`t7m_changelog.png`、`t7n_manual_modal.png` | 16 |
| W5 几何/版本 | `t7k_A_main.png`、`t7k_B_main.png` | 2（与上组/上上组不重复计：上组已含 `t7k_A_ask/t7k_B_ask`，合计 3+7+10+8+7+16+2=53） |

- 抽样完整性（`parse.py` 05:21）：53 张 PNG 均为合法 PNG 魔数；样例 `t1_terms.png` 85,697 B、mtime 04:23:29、sha256 前 16 位 `9c7a911f778c5dce`；`t1_main.png` 84,970 B `203a4d5ff3157244`；`t6_cancel.png` 65,374 B `9e5f62335a0dbdaa`；`t7d_stream.png` 144,337 B `472e47aac919a6fd`；`t7k_A_main.png` 60,569 B `980241f577dfbc5f`；`t7m_changelog.png` 86,893 B `6498805c156199cc`；`t7n_manual_modal.png` 57,818 B `3abc8572268f39f3`；`t7f_notify.png` 48,467 B `0144a4fadf99ea7a`。
- 原始 77 张探针截图在 `D:\probe_test\stage7\dx-app-gui\`；归档为筛选后的 53 张（3.9 MB 量级）。

## 6. 测试与门禁

### 6.1 合并验证（lead，2026-12-19 05:18–05:21，日志 `D:\probe_test\stage7-verify-tmp`）

| 门禁 | 命令 | 结果 |
| --- | --- | --- |
| 格式 | `cargo fmt --all --check` | 通过（`fmt.log` 0 B，无输出） |
| Lint | `cargo clippy --workspace --all-targets --offline -- -D warnings` | 通过（`Finished dev profile ... in 0.34s`，无 warning） |
| Rust 测试 | `cargo test --workspace --all-targets --offline` | **29 个 test result 段，1243 passed / 0 failed / 0 ignored**（`test.log` 175,530 B；逐 crate：dx-shell 45、dx-app 111、dx-session 80+17+6+59、dx-media 115、dx-device 252 等） |
| 前端测试 | `python -B -m unittest tests.test_webui_stage7` | **Ran 63 tests in 0.292s — OK**（`webui_test.log`） |
| 冻结 exe | `parse.py` 计算 `D:\probe_test\stage7\dx-app-gui\dx-app.exe` | 8,319,488 B、SHA-256 `86f66713…bbb56c`、mtime 04:57:29 与报告一致 |

- `dx-shell` 独立测试：`cargo test -p dx-shell --offline` = **45 passed / 0 failed / 0 ignored**（lib，0 doc tests；0.07 s，05:05 复跑），配套示例 `examples/shell_smoke.rs` 走真实窗口 smoke（S1）。
- `tests/test_webui_stage7.py` 12 个测试类：`CspTests`、`NativeTitleBarTests`、`BindingTests`、`LogPollingTests`、`TermsTests`、`AskCloseTests`、`UpdateTests`、`ResetSettingsTests`、`ErrorEnvelopeTests`、`LegacyProtocolTests`、`BridgeContractTests`、`SyntaxTests`。
- `rust/dx-app/tests/stage7_cli.rs`（1,468 行，27 个测试函数）覆盖：`act_name_table_matches_frozen_contract`、`unknown_act_returns_false_and_is_logged`、`snapshot_exposes_all_frontend_keys`、`logs_are_paged_filtered_and_bounded`、`set_rejects_unknown_field_missing_value_and_bad_types`、`set_validates_ranges_and_enumerations`、`set_persists_and_reloads_settings`、`theme_and_close_action_mapping`、`unfinished_acts_report_e_unimplemented_objects`、`doc_and_privacy_serve_embedded_assets`、`doc_bodies_report_the_running_version_and_date`、`accept_terms_is_fail_closed_and_gates_auto_stream`、`reset_settings_restores_defaults`、`open_url_and_open_dir_reject_hostile_targets`、`answer_and_log_contracts`、`save_log_returns_report_object`、`stop_when_idle_is_a_noop_and_quit_flag`、`save_settings_act_returns_true`、`geometry_roundtrip_persists_and_rejects_out_of_range`、`ui_events_and_shutdown_are_safe_and_idempotent`、`shell_log_is_routed_to_the_log_ring`、`gui_cli_parses_flags_and_reports_errors`、`gui_help_and_dispatch_through_the_cli` 等。

### 6.2 合并树与 s7rs 冻结副本对比（`compare.py`，05:21 复核）

- 对比范围 26 个文件（`rust/dx-shell/**`、`rust/dx-app/src/cli/gui.rs`、`rust/dx-app/tests/stage7_cli.rs`、`tests/test_webui_stage7.py`、`rust/dx-app/assets/*`、`host/webui/web/*`）：**17 SAME / 9 DIFF / 0 MISSING**；9 个 DIFF 全为 `rust/dx-shell` 源文件。空白归一化后 8 个仍 DIFF、`single.rs` 仅排差异；即合并树 dx-shell 源文件与 s7rs 冻结副本存在实质内容差异（合并树为当前 fmt/clippy/test 通过的版本，文件行数亦不同，如 `gui.rs` 788 行/29,300 B）。
- 对 `report.json` 的 `frozen_artifacts` 核对：`web_assets` 5 项全部一致；`dx_shell_sources` 12 项中 `Cargo.toml`、`theme.rs`、`shim.js` 3 项一致，其余 9 项（`lib.rs`、`bridge.rs`、`close.rs`、`assets.rs`、`gui.rs`、`single.rs`、`tray.rs`、`winhook.rs`、`examples/shell_smoke.rs`）哈希与冻结值不同。**处理**：以合并树当前源码及其 fmt/clippy/test 结果为准（§6.1），`report.json` 的 `frozen_artifacts.dx_shell_sources` 建议在发布前按合并树刷新或在发布说明中标注；`dx-app` 后端、前端资源、测试文件与 `report.json` 冻结哈希一致（`gui.rs` 后端 103,258 B、`stage7_cli.rs` 45,127 B、`test_webui_stage7.py` 46,062 B 未列入 frozen 清单）。
- 证据文件哈希：`docs/evidence/stage7/implementation.md` 23,918 B `491988c7a1bcacc45264f87571f2112d4a1f818e1b23fb8475fcb32101928955`；`docs/evidence/stage7/gui/report.json` 12,675 B `793139bd245c37165684ef9709ef494cb337f438cbb53efff7151dd2365f142c`。

### 6.3 复现命令

```powershell
$r = 'D:\probe_test\droid-extend-s7merge'
Set-Location $r
cargo fmt --all --check
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo test --workspace --all-targets --offline
cargo test -p dx-shell --offline
python -X utf8 -B -m unittest tests.test_webui_stage7 -v
# 构建并运行原生 GUI（opt-in）：
$env:CARGO_TARGET_DIR = 'D:\probe_test\stage7\s7rs-target'
cargo build -p dx-app --offline
& "$env:CARGO_TARGET_DIR\debug\dx-app.exe" gui --data-dir <DATA_DIR> [--minimized] [--stream]
```

## 7. 缺陷修复 B1–B8

| 编号 | 位置 | 缺陷与根因 | 修复与验证 |
| --- | --- | --- | --- |
| B1 | `dx-shell/src/gui.rs` | askClose 点「取消」后关闭流程状态机未复位（死路） | `CloseMachine::on_ask_cancelled` 复位 `Idle`；前端 `__dxAskHost` MutationObserver 同步；单测 `cancelled_ask_returns_to_idle_and_can_ask_again` + 真窗回归（W2） |
| B2 | `dx-shell/src/gui.rs` | 几何漂移：`save_geometry` 存 outer 尺寸而 `WindowBuilder::with_inner_size` 按 inner 恢复，每次重启 +18×47 | 存 inner（`GetClientRect` 边框差；最大化 `GetWindowPlacement.rc_normal`+`AdjustWindowRectEx`）；新增 `geometry_stores_inner_size_and_normal_position`；两次重启 rect 恒 1322x988（W5） |
| B3 | `dx-shell/src/gui.rs` | tao 0.38 `ControlFlow::WaitUntil` 空闲不唤醒，hook/tray/ask 超时不被轮询 | `with_user_event` + 50 ms `dx-shell-wake` 线程 `EventLoopProxy::send_event(Wake)` + 闭包轮询，改 `ControlFlow::Wait` |
| B4 | `dx-shell/src/gui.rs` | `RefCell` 可重入 panic：`handle_ipc` 持 `state.borrow_mut()` 期间 `EvaluateScript/ShowWindow` 同步泵消息重入闭包 | 闭包全部 `try_borrow_mut/try_borrow`；`CloseRequested` 记 `pending_close` 下个 Wake 处理 |
| B5 | `dx-shell/src/gui.rs` | ask 超时双隐藏：前端 15 s 定时器 `win("tray")` 与壳 15 s watchdog 同时触发 | `WinAction::Tray` 先 `close.on_tray_chosen()` 置 `Idle` 再 `hide_to_tray` |
| B6 | `dx-shell/src/winhook.rs` | hook 线程 `WM_DESTROY` 未 `PostQuitMessage` 致 Drop/测试挂起；测试并发注册同名窗口类 | 补 `PostQuitMessage`；测试加静态 `HOOK_TEST_LOCK` 串行 |
| B7 | `dx-app/src/cli/gui.rs` | 关于/使用说明显示旧版本 v2.4.9 | `doc_value`/`about_body`/`manual_body` 用 `dx_core::VERSION` 动态替换 + `APP_DATE="2026-12-19"`；真窗核对（W5）与测试 `doc_bodies_report_the_running_version_and_date` |
| B8 | `host/webui/web`（s7fe） | 前端 close/ask/reset/update 死路、条款 fail-closed、日志轮询等缺陷 | stage7-frontend-dev 修复（`app.js` +454/−62 行等）并合并入 s7merge；63 Python tests 覆盖（`AskCloseTests`/`ResetSettingsTests`/`UpdateTests`/`TermsTests`/`LogPollingTests`） |

- 另 3 项工程教训（非缺陷）：`file://` 下 IPC 不通→必须自定义协议 `dx://localhost`；eval 注入 JS 只用 ASCII；`wry::WebView` 非 Clone 需 `Rc<RefCell<Option<WebView>>>`。

## 8. 偏差、限制、未验证与观察项

### 8.1 GAP-1 关闭（列为 OBS-1）

- 阶段 6 报告的 GAP-1「`release_input` 无 GUI 调用方」**已关闭**：`UiEvent::HiddenToTray` → `handle.release_input()` → `release_touch("控制窗口已关闭")` → `TouchServer::release` 返回是否存在持有中的按压（`server.rs:988-999`）。`gui.rs:2712-2715` 在 `Ok(true)` 时记 `窗口已隐藏到托盘，触控输入已释放。`，`Ok(false)` 静默，`Err` 记 `释放触控输入失败: {err}`。真机 mirror 回归收进托盘时手机未按压故 `Ok(false)`、无日志——**调用确实发生**，行为正确；建议未来隐藏时无条件记一行状态（非阻塞）。

### 8.2 限制与 UNVERIFIED（综合 `report.json` `limitations_unverified` 与 `implementation.md` §5）

| 编号 | 项 | 说明 |
| --- | --- | --- |
| U1 | extend 模式 / VDD 安装-修复-卸载 | 本机 MttVDD 设备状态 Error，点击开始投屏触发 dx-display 提权 UAC（安全桌面），非提权会话无法点击；extend/VDD 真机链路 UNVERIFIED；mirror 已真机验证（dx-display 本体阶段 4 已验；x264+gdigrab 因 ddagrab+NVIDIA nvenc 在 AMD iGPU 失败而采用） |
| U2 | 真实 Windows 关机/重启 | 仅向 hook 窗口注入 `WM_QUERYENDSESSION`/`WM_ENDSESSION` 验证 `shutdown reason=PowerOff`+`save_geometry`+退出；未实际关机；也未验证 tao 自身对 `WM_ENDSESSION` 的处理（tao 可能直接 exit） |
| U3 | DWM 暗色标题栏视觉 | `DwmSetWindowAttribute(20/19)` 返回 `S_OK`（hr=0），但本机 `ColorPrevalence=1` 系统强调色覆盖标题栏（像素恒强调蓝 (10,81,131)），暗/亮跟随外观未目视确认；需 `ColorPrevalence=0` 机器复验；ADR-010 兜底已记录 |
| U4 | 托盘图标外观与菜单点击 | `NIM_ADD` 成功、`DroidExtendTrayWindow` 存在，但未用真实鼠标点击托盘图标/右键菜单「显示/退出」（代码路径+单测覆盖）；`tray-icon` crate 未采用（手写 `Shell_NotifyIconW`） |
| U5 | 多显示器 / 多 DPI / Windows 10 | 仅本机 125% 单屏（逻辑 1000×640→物理 1268×847）验证；跨屏与 DPI 切换未测 |
| U6 | WebView2 Runtime 缺失降级 | 本机已装 159.0.4402.55；缺失时的报错文案/安装引导未验；固定版本分发不考虑 |
| U7 | release 构建/安装目录部署/UAC 提权 | 本阶段仅 debug 候选与 dev profile；release 构建与安装器由 auto_release 在发版时重建，不计入本验收 |
| U8 | `checkUpdate`/`installUpdate` | 按 ADR-008 留阶段 9，显式 `E_UNIMPLEMENTED`，不做在线更新验证 |
| U9 | autostart 真窗点选 | 仅 settings 字段/契约测试，未在真实窗口点选验证（启动参数 `--minimized` 由 W/S1 间接覆盖托盘启动路径） |
| U10 | 最大化状态恢复 | `save_geometry` 记录 `maximized` 字段，但恢复时尚未设置 maximized 状态（普通 restore 正常，W5） |
| U11 | 前端 CSP 控制台 | devtools 关闭无法直读 WebView 控制台；以页面功能正常与 `__jserror` 未触发间接判断 |
| U12 | `dx-app gui --stream` 真窗自动开流 | 真机流式由页面点「开始投屏」触发；`autoStream` 仅在 shell_smoke 与契约测试覆盖 |

### 8.3 观察项（OBS）

| 编号 | 观察 |
| --- | --- |
| OBS-1 | GAP-1 关闭：`HiddenToTray` 调用 `release_input()`；`Ok(true)` 才记 `窗口已隐藏到托盘，触控输入已释放。`（`gui.rs:2709-2717`），非按压时无日志（§8.1） |
| OBS-2 | 合并树 `rust/dx-shell` 9 个源文件哈希与 `report.json` `frozen_artifacts.dx_shell_sources` 不一致（与 s7rs 冻结副本也有 9 个 DIFF、空白归一化后 8 个仍 DIFF）；合并树已通过 fmt/clippy/test，建议发布前刷新 `report.json` 冻结清单或注明以合并树为准（§6.2） |
| OBS-3 | `report.json` W5 截图清单引用 `t7n_manual_page.png`，归档目录实际文件为 `t7n_manual_modal.png`；S1 引用的 `shell-smoke\shell_window*.png` 位于 `D:\probe_test\stage7\shell-smoke\` 未归档进 `docs/evidence/stage7/gui/screenshots/` |
| OBS-4 | 关于页链接区「使用说明」按钮是外链（`open_url`→白名单→GitHub README）；真正 manual reader 路径为 设置→使用说明→打开使用说明（W5 已验证） |
| OBS-5 | 真机 adb server 重启会弹 Windows 防火墙对话框遮挡自动化点击（环境行为，非缺陷） |
| OBS-6 | 日志启动行仍显示 `DroidExtend v3.0.0-beta.6 启动`：`dx_core::VERSION` 未 bump（发版步骤，不在本阶段范围）；关于/使用说明已按 `VERSION` 动态输出（B7） |
| OBS-7 | 本阶段 `tools/tmp` 目录未随合并树提供：`tools/tmp/stage7*` 探针脚本留在探针机 `D:\probe_test\stage7\`、`stage7-verify-tmp`；证据归档仅 `docs/evidence/stage7/{implementation.md,gui/report.json,gui/screenshots/}` |
| OBS-8 | `implementation.md` 记录码行数（gui.rs 607 行等）为阶段实施中间值，`gui.rs` 后续增修（几何 FFI、测试等）至 788 行/29,300 B；文档与合并树行数以文件字节/哈希为准 |

### 8.4 验证边界

- 本验收限 **阶段 7 合并树当前源码**（分支 `stage7-merge`，未提交状态）与真实窗口探针所用 debug 候选 `86f66713…bbb56c`。此后修改阶段 7 源码、重建发布 exe 或修改前端资源/测试，须重新执行 §6 门禁与真窗回归，本结论不自动延续。
- `dx-app gui` 为 opt-in，不改变 beta.8 默认宿主（旧 pywebview）的行为；旧宿主路径的回归仍由既有测试与阶段 6 结论覆盖。
- 文档/发布元数据（版本号、CHANGELOG、发布事实）改动不影响代码结论。

## 9. 证据索引

### 9.1 仓库内证据（`docs/evidence/stage7/`）

| 文件 | 大小 | SHA-256 |
| --- | --- | --- |
| `implementation.md` | 23,918 B | `491988c7a1bcacc45264f87571f2112d4a1f818e1b23fb8475fcb32101928955` |
| `gui/report.json` | 12,675 B | `793139bd245c37165684ef9709ef494cb337f438cbb53efff7151dd2365f142c` |
| `gui/screenshots/*.png` | 53 张 | 合法 PNG；样例见 §5.4 |

### 9.2 探针机证据（不在仓库，供复核）

- `D:\probe_test\stage7\dx-app-gui\`：冻结 exe、data1–data4 数据目录、`tools/ffmpeg`、`dist/DroidExtend.apk`、原始 77 张截图与真机/真窗脚本（`t1_..t7z_*.py`、`t7k_geom.py` 等）。
- `D:\probe_test\stage7\shell-smoke\`：`dx-shell-smoke.exe` 与 smoke/session_hook/ask_flow/theme 脚本及日志（`smoke_ask_timeout.log`、`smoke_ask_quit.log`、`smoke_ask_tray2.log`、`smoke_theme.log` 等）。
- `D:\probe_test\stage7-verify-tmp\`：合并验证 `fmt.log`、`clippy.log`、`test.log`、`webui_test.log`、`parse.py`、`compare.py`。

### 9.3 合并树源码清单与哈希（s7merge，05:20–05:21 计算）

| 文件 | 字节 | SHA-256（小写） |
| --- | --- | --- |
| `rust/dx-shell/Cargo.toml` | 535 | `016a8497d695dcd1ffd01b4b967c868140fe138920665b9ce0dcc3b5021127b9` |
| `rust/dx-shell/src/lib.rs` | 4,769 | `3a031a778627de547217b3d53b2d856bc7449a9c8728d40e5e72bfe76cb83434` |
| `rust/dx-shell/src/bridge.rs` | 32,458 | `e6b1573fb391a8ef5a094d9ccaa3c828ac487abcf54c334c09c5552943a29d84` |
| `rust/dx-shell/src/close.rs` | 10,752 | `9e5c43635dd5da1bc9dd097fffc72fa5c8d5bdde04fcfcfe3e123752c4cf1f61` |
| `rust/dx-shell/src/theme.rs` | 2,828 | `545aaa33ac9834aba54607fb6000ab105e9d569b5246f6e2afb4c9219c666c76` |
| `rust/dx-shell/src/assets.rs` | 3,813 | `ccfcd1a16de7738cb92a4d94cbd987ff8df6f2104ad6d19b241345a8d05cbca6` |
| `rust/dx-shell/src/shim.js` | 3,019 | `bd1d156638bb0c2b13d0890afd23493ef9f02def5c6301df008b316215c77cc1` |
| `rust/dx-shell/src/gui.rs` | 29,300 | `c533dee102a6eab1c6517270dbe01c54a5dcf3771a2dd8f3a84003ffa7f21858` |
| `rust/dx-shell/src/single.rs` | 4,501 | `4f747dc2f8bdd91bf70ffd3bedcb7ccc6bf212e2752e7aabc22a91dbdf083374` |
| `rust/dx-shell/src/tray.rs` | 14,360 | `735d9c66f3cda178d7eadd3e17ebb32c2725fa8be706677ab9a5613c6bb0c927` |
| `rust/dx-shell/src/winhook.rs` | 11,911 | `08f365382a60e0404c54db9aa54edea829052114603108337dc417b3a7dd3daf` |
| `rust/dx-shell/examples/shell_smoke.rs` | 8,471 | `352658644fe5289158bb5a5961fd279ab44898c8ee305822435ef564151c465d` |
| `rust/dx-app/src/cli/gui.rs` | 103,258 | `bb756d58aa0915bd084aa88a531d5bb53af7895cde5484c9ccd8762bed2307c3` |
| `rust/dx-app/tests/stage7_cli.rs` | 45,127 | `0907da77dcdb4363…`（前 16 位；compare.py `LINES 1468`） |
| `rust/dx-app/src/cli.rs` | 56,290 | `9866d81c7b461519…`（前 16 位） |
| `rust/dx-app/src/lib.rs` | 2,219 | `5bab79c5a406858f…`（前 16 位） |
| `rust/dx-core/src/lib.rs` | 3,343 | `e7df9ecaf6a6cdcc…`（前 16 位） |
| `host/webui/web/app.js` | 52,607 | `ac58e7dcfbdcd8ed2f8aaf22e17464311b88826118a9aced1efc15b32092242f` |
| `host/webui/web/index.html` | 5,364 | `f157c69c0003d2b9001f0fd3d7acc276eb9d4eacae9f5b602d0588eda311ecbb` |
| `host/webui/web/style.css` | 18,684 | `2aff52440a5cc480db4986a3ce399639cf1852ef214d891c3ba3efb366345601` |
| `tests/test_webui_stage7.py` | 46,062 | `0baddf3811bea703c044267eafa278f125436bde8540c1084db55d7f89a6b97f` |

- 前端资源冻结哈希（`report.json` `web_assets`）：`index.html F157C69C…`、`app.js AC58E7DC…`、`style.css 2AFF5244…`、`donate-wechat.png 8C152070…`、`donate-alipay.png A33D8250…`——与合并树一致。
- 仓库状态：分支 `stage7-merge`，HEAD `d6e7d25`；`git status --short` 显示 10 个 `M`（`host/webui/web/{app.js,index.html,style.css}`、`rust/Cargo.lock`、`rust/dx-app/src/{cli.rs,lib.rs}`、`rust/dx-core/src/lib.rs`、`rust/dx-core/tests/stage1_contract.rs`、`rust/dx-shell/{Cargo.toml,src/lib.rs}`）与 15 个 `??`（`docs/evidence/stage7/`、`rust/dx-app/assets/`、`rust/dx-app/src/cli/gui.rs`、`rust/dx-app/tests/stage7_cli.rs`、`rust/dx-shell/examples/`、`rust/dx-shell/src/{assets,bridge,close,gui,shim.js,single,theme,tray,winhook}`、`tests/test_webui_stage7.py`）；本报告只新增 `docs/阶段7-GUI与应用集成.md`。

## 10. 回滚与后续

### 10.1 回滚

- `dx-shell` 为独立 crate 增量、`dx-app gui` 为 opt-in 子命令；回滚阶段 7 只需还原/停用 `rust/dx-shell` 与 `dx-app` 的 gui 路由、`dx-core` STAGE 常量与断言、前端三文件（`host/webui/web` 覆盖回 s7rs 前版本）；`beta.8` 默认宿主仍是旧 pywebview `DroidExtend.exe`，旧路径不受影响。
- 设置新增字段（`theme`、窗口几何等）向后兼容；旧宿主忽略未知字段。

### 10.2 后续阶段

- **beta.8（当前发布窗口）**：预发布 `v3.0.0-beta.8`，默认宿主不变（pywebview），`dx-app gui` 作为可选原生宿主随附；发布说明须标注：GUI 为 opt-in、5 个 Unimplemented、UNVERIFIED 清单（§8.2，尤其 extend/VDD、真实关机、DWM 视觉、托盘点击、多屏/DPI、WebView2 缺失）。
- **阶段 8**：Android 客户端与触摸认证握手（ADR-011）；与阶段 7 前端/壳无冲突。
- **阶段 9**：在线更新（`checkUpdate/installUpdate`，ADR-008）与最小提权 helper（ADR-011 L333）。
- **阶段 10**：切换默认宿主为 Rust 原生（`dx-app gui`），移除 Python 宿主（`host/webui/main.py`、`host/session.py` 等），届时补齐 U3/U4/U5/U6/U10/U12 验证并关闭 GAP-1 建议项。

### 10.3 发布事实与版本机制

目标版本 `3.0.0-beta.8`（预发布）；`dx-core` `STAGE=7`、`STAGE_NAME="gui-app-integration"`（`dx-core/src/lib.rs` 注释与常量已改，`dx-core/tests/stage1_contract.rs` 断言同步在合并树修改中）；版本号与发布流程沿用 `tools/auto_release.py` / `tools/release.py --prerelease` 机制（版本文件更新、门禁、三产品构建、Python 套件、commit/push/tag/GitHub release、资产上传与 API 校验 prerelease/三行警告/资产哈希/`latest != tag`），本阶段尚未执行任何 commit/tag/上传/CI。

**发布事实尚未产生，以下占位待发布后回填（不预填未发生的 commit/哈希）**：`[[RELEASE_FACTS]]`

| 发布事实 | 状态 |
| --- | --- |
| release commit / tag `v3.0.0-beta.8` | 待发布后回填 |
| GitHub release URL / prerelease 与三行警告校验 | 待发布后回填 |
| 资产（APK / exe / 安装包）大小与 SHA-256、CI/auto_release 结果 | 待发布后回填 |
| `docs/evidence/stage7/release/` 与证据索引 | 待发布后回填 |

—— 报告完 ——
