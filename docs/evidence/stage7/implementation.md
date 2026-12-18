# 阶段 7 dx-shell 实施记录（stage7-recon）

时间：2026-12-19 03:06–04:30（+08）｜分支 worktree：`D:\probe_test\droid-extend-s7rs`（branch `stage7-rust`）｜写入范围：`rust/dx-shell/**`、`tools/tmp/stage7-recon/**`
构建：`CARGO_TARGET_DIR=D:\probe_test\stage7\s7rs-target`，`cargo test -p dx-shell --offline` = **45 passed / 0 failed**（0.07s，05:05 复跑）；真实窗口 smoke 全部 PASS。
上位决策：lead 2026-12-19 03:00（m00317）与 03:06（m00390）批准 **wry 0.58.2 + tao 0.38.0 + 自定义协议 dx://localhost + 原生 DWM 标题栏（ADR-010 兜底）+ dx-app gui 子命令 opt-in**。

## 1. 交付物（rust/dx-shell）

| 文件 | 行数 | 内容 |
|---|---|---|
| `Cargo.toml` | 18 | 依赖 dx-session / dx-update / dx-core / serde_json 1；`[target.'cfg(windows)'.dependencies]` tao = "0.38"、wry = "0.58" |
| `src/lib.rs` | 124 | 常量 STAGE=7、STAGE_NAME="gui-app-integration"、STAGE_SUMMARY、WINDOW_TITLE="DroidExtend"、DEFAULT_WINDOW_SIZE=(1000.0,640.0)、MIN_WINDOW_SIZE=(880.0,600.0)；GuiOptions；ShellError；`run_gui(options, backend: Box<dyn HostBackend>) -> Result<i32, ShellError>`（非 Windows 返回 Err(Unsupported)）；re-export |
| `src/bridge.rs` | 761 | 28 act、29 set 字段、信封、HostBackend trait、dispatch_act/dispatch_logs、错误码与结构化错误值、URL/目录/字段白名单；13+ 单测 |
| `src/close.rs` | 229 | CloseAction/CloseState/CloseMachine（DEFAULT_ASK_TIMEOUT_MS=15000）、CloseDecision；8 单测 |
| `src/theme.rs` | 81 | ThemePreference{Auto,Light,Dark}、Appearance{dark:bool}、preference_from_value |
| `src/assets.rs` | 64 | include_str!/include_bytes! 五个前端资源（`../../../host/webui/web/*`）+ SHIM_JS；Asset{content_type,body}；lookup(path)；INDEX_URL="dx://localhost/index.html" |
| `src/shim.js` | 50 | `window.__dxNativeHost=true`；window.pywebview.api={snapshot,logs,act,drag,win,theme_frame} → Promise；window.__dxResolve(id,resp)；window error → __jserror；load 后 body.classList.add('native-titlebar') + 60ms 后 dispatch Event('pywebviewready') |
| `src/gui.rs` | 607 | tao 窗口 + wry WebView2 + 事件循环 + IPC + win 动作 + 关闭状态机 + 主题 + 托盘/会话轮询 |
| `src/single.rs` | 123 | 单实例互斥体 `Local\DroidExtend.SingleInstance`；第二实例 `activate_existing_with_retry("DroidExtend", 10)` 置前并 exit 0 |
| `src/tray.rs` | 362 | 手写 Shell_NotifyIconW（NIF_MESSAGE\|NIF_ICON\|NIF_TIP，IDI_APPLICATION），隐藏窗口类 `DroidExtendTrayWindow`，WM_TRAY_CALLBACK=0x8001，左键/双击→Show，右键→TrackPopupMenuEx（显示/退出）；NIM_ADD 同步握手成功才返回 Ok |
| `src/winhook.rs` | 280 | 隐藏顶层窗口类 `DroidExtendSessionHookWindow`（title DroidExtendSessionHook），处理 WM_QUERYENDSESSION（返回 1）→SessionEvent::QueryEndSession、WM_ENDSESSION(wParam=1)→EndSession、WM_POWERBROADCAST→PowerSuspend/PowerResume；WM_DESTROY→PostQuitMessage |
| `examples/shell_smoke.rs` | 197 | StubBackend 真实窗口 smoke（env DX_SMOKE_LOG/DATA/CLOSE/THEME/STREAM；150s watchdog） |

## 2. 冻结的公共 API / 契约（最终版）

### 2.1 桥接方法（ICP 信封）
- JS→Rust：`window.ipc.postMessage(JSON.stringify({id:u64, method:"snapshot"|"logs"|"act"|"drag"|"win"|"theme_frame", args:[...]}))`；载荷上限 MAX_PAYLOAD_BYTES=65536。
- Rust→JS：`window.__dxResolve(id, {"id":id,"ok":true,"result":...})` 或 `{"id":id,"ok":false,"code":"E_*","message":...}`；shim：ok→resolve(result)，ok:false→reject(Error(message))。act 的业务失败用 **resolve 结构化对象**（`{ok:false,code,message}`），不 reject。
- 错误码：E_BAD_JSON / E_BAD_ARGS / E_UNKNOWN_METHOD / E_UNKNOWN_ACT / E_FORBIDDEN / E_UNIMPLEMENTED / E_IO / E_BUSY / E_CANCELLED / E_INTERNAL。
- 方法语义：
  - `snapshot` → backend.snapshot() 原样返回；`logs(since:u64=0)` → 必须是数组否则 E_INTERNAL。
  - `act(name, payload={})` → dx-shell 先行校验/处理的 act：`set`（字段白名单 29 项，缺 field/value→E_BAD_ARGS）、`quit`（dx-shell 自己返回 true 并触发退出，**不调用 backend.act**）、`open_url`（仅允许前缀 `https://github.com/Blank2007/DroidExtend`、`https://learn.microsoft.com/microsoft-edge/webview2/`，否则 E_FORBIDDEN 结构化值）、`open_dir`（规范化后必须在 backend.allowed_dir_roots() 下，否则 E_FORBIDDEN）、`openDir`（which∈{root,config}）、`doc`（which∈{manual,changelog,about,license}，小写归一化）、`answer`（{id:number, ok:bool}）、`log`（text 须 string/null）；其余 19 个交 backend.act。未知 act → 返回 false（旧语义，不报错）。backend 返回 ActReply::Unimplemented(name) → 页面得到 `{ok:false, code:"E_UNIMPLEMENTED", unimplemented:true, message:"操作 <name> 在当前 Rust 宿主中尚未实现。"}`。
  - `drag` → 回 true 后 `PostMessageW(hwnd, WM_NCLBUTTONDOWN(0x00A1), HTCAPTION(2), 0)`（旧自绘标题栏遗留，新前端 native-titlebar 不再调用）。
  - `win(action)`：`min`→ShowWindow(SW_MINIMIZE)；`max`/`dbl`→IsZoomed+SW_RESTORE/SW_MAXIMIZE+ui_event(MaxChanged)；`menu`→eval `document.getElementById('btnMenu').click()`；`close`→关闭状态机返回 "quit"|"tray"|"ask"；`tray`→on_tray_chosen+hide_to_tray 返回 "tray"；未知→true。
  - `theme_frame` → apply_theme（DWM + body.light）返回 true。
  - `__jserror` → 记 err 日志（无回包）。

### 2.2 28 act（冻结顺序，对应 host/webui/bridge.py）
set, start, stop, save_settings, log, open_url, open_dir, quit, installDriver, uninstallDriver, diagnose, linkspeed, cursorCheck, testNotify, checkUpdate, installUpdate, saveLog, doc, cleanupOrphans, vddOff, installUsbDriver, installApk, openDir, answer, privacy, acceptTerms, autoStream, resetSettings。

### 2.3 `act("set")` 字段（SET_FIELD_NAMES，29 项，对应 core.py:335-395）
res, w, h, hz, fps, bitrate, quality, posX, posY, autoStreamWait, encoder, rc, preset, backend, position, mode, theme, language, closeAction, vddOffMode, notify, drawMouse, touch, matchPhone, reinstallApk, autoStream, autostart, checkUpdates, checkPrerelease。
（field=="theme" 且 backend 返回 Bool(true) 时 dx-shell 立即 apply_theme 并 eval body.light。）

### 2.4 HostBackend trait（dx-shell::bridge；由 dx-app 实现）
必选：`snapshot(&mut self)->Value`、`logs(&mut self, since:u64)->Value`（数组 `[{n,t,m,tag}]`）、`act(&mut self, name:ActName, payload:&Value)->ActReply`、`shutdown(&mut self, reason:ShutdownReason)`。
可选（默认）：`open_url(&mut self,&str)->bool`(false)、`open_dir_path(&mut self,&Path)->bool`(false)、`open_dir_kind(&mut self,OpenDirKind)->bool`(false)、`allowed_dir_roots(&self)->Vec<PathBuf>`(空=全拒)、`appearance(&self)->Appearance`(`Appearance::default()`)、`close_action(&self)->CloseAction`(Ask)、`saved_geometry(&self)->Option<WindowGeometry>`(None)、`save_geometry(&mut self,WindowGeometry)`、`ui_event(&mut self,UiEvent)`、`shell_log(&mut self, level:&str, message:&str)`。
类型：ActReply{Bool(bool),Value(Value),Unimplemented(&'static str)}；ShutdownReason{Quit,PowerOff}；UiEvent{HiddenToTray,Shown,ThemeChanged(bool),MaxChanged(bool)}；WindowGeometry{x:i32,y:i32,width:u32,height:u32,maximized:bool}；OpenDirKind{Root,Config}；Appearance{dark:bool}；CloseAction{Quit,Tray,Ask}（parse/as_str）；ThemePreference{Auto,Light,Dark}。

### 2.5 启动/运行行为
1. 单实例互斥体：已有实例→激活其 DroidExtend 窗口（SetForegroundWindow/ShowWindow），当前进程返回 exit code 0。
2. SessionHook 线程先启动；日志 `dx-shell stage 7 starting`。
3. `EventLoopBuilder::<ShellUserEvent>::with_user_event().build()` + 后台 `dx-shell-wake` 线程每 50ms `EventLoopProxy::send_event(ShellUserEvent::Wake)` 唤醒主循环（**tao 0.38 Windows 的 ControlFlow::WaitUntil 在空闲时不触发**，见 §4）。closure 用 `try_borrow_mut`（WebView2 EvaluateScript/ShowWindow 会同步重入，CloseRequested 记为 pending_close 下个 Wake 处理）。
4. tao WindowBuilder：title DroidExtend、LogicalSize 1000x640、min 880x600、with_visible(!minimized)；若有 saved_geometry→PhysicalSize+PhysicalPosition。
5. DWM：`DwmSetWindowAttribute(hwnd, 20|19, &1i32, 4)`，日志 `window created hwnd=0x... dark=... dwm20=... dwm19=...`（本机 color prevalence 下视觉 UNVERIFIED，见 §5）。
6. WebContext::new(options.data_dir)（None=wry 默认 exe 旁 `*.WebView2`）；WebViewBuilder：with_initialization_script(SHIM_JS)、with_custom_protocol("dx")（仅 5 个已知资源，其余 404，Cache-Control: no-store）、with_url("dx://localhost/index.html")、with_devtools(false)、with_ipc_handler。**必须自定义协议**：file:// 下 IPC 不通（spike 实测）。
7. 日志 `webview built` 后 apply_theme（DWM + `body.classList.toggle('light', !dark)`）。
8. 托盘：Tray::spawn 成功→日志 `tray icon ready`；失败→warn `tray unavailable: ...`。
9. 启动计划 plan_startup(minimized, tray_ok, stream)：minimized&&tray_ok→ui_event(HiddenToTray)+日志 `started minimized to tray`（窗口 hidden，未调用 ShowWindow 隐藏——用 with_visible(false) 起窗）；minimized&&!tray_ok→ShowWindow(SW_SHOW)+SetForegroundWindow+warn `no tray icon; showing the window instead of minimizing`；stream（GuiOptions.stream）→ **dispatch_act(backend,"autoStream",{})**（不是 start），日志 `autoStream result: ...`；旧 --stream 语义由 dx-app 的 autoStream 实现（检查开关/条款/autoStreamWait/手机连接/可取消）。
10. 关闭状态机（close.rs）：Idle→（close_action Ask）Asking{since_ms} + eval `window.askClose()`；15s 超时→托盘；重复 close 请求 Ignore 不叠加；close_action Quit→begin_shutdown(Quit)；Tray→hide_to_tray；frontend askClose 的「退出」→ act("quit")（dx-shell 处理→begin_shutdown(Quit)）；「收进托盘」→ win("tray")（on_tray_chosen→hide_to_tray，不退出）。
11. begin_shutdown(reason)：日志 `shutdown requested: {reason:?}`→save_geometry（GetWindowRect/IsZoomed，宽<400 或高<300 忽略）→ShowWindow(SW_HIDE)→tray=None→backend.shutdown(reason)→exit_requested→close.finish；事件循环设 ControlFlow::Exit；tao LoopDestroyed 日志 `message loop destroyed` 并 process::exit(0)。
12. hide_to_tray：无托盘→begin_shutdown(Quit)；否则 save_geometry→SW_HIDE→visible=false→ui_event(HiddenToTray)→日志 `window hidden to tray`。托盘 Show/双击/菜单显示→show_window（SW_SHOW+SetForegroundWindow、ui_event(Shown)、日志 `window shown from tray`）；托盘菜单退出→on_quit_chosen+begin_shutdown(Quit)。
13. 会话 hook（另一线程）：QueryEndSession/EndSession→begin_shutdown(PowerOff)；PowerSuspend/PowerResume 忽略。
14. apply_theme：DWM attr 20/19 + eval `theme_class_script(dark)`（body.light = !dark；仅 ASCII JS）。
15. 日志/错误：IPC 解析失败回 id=0 的 E_* 信封；act 校验失败调 backend.shell_log("err", msg) 并回结构化 {ok:false,...}。

### 2.6 前端资源
assets::lookup 支持 /index.html（/ 亦同）、/app.js、/style.css、/assets/donate-wechat.png、/assets/donate-alipay.png；MIME 依次 text/html; charset=utf-8、application/javascript; charset=utf-8、text/css; charset=utf-8、image/png。资源来自 s7rs `host/webui/web`（s7fe 版：app.js 52,607B SHA AC58E7DC…、index.html 5,364B F157C69C…、style.css 18,684B 2AFF5244…）。CSP（index.html meta）在 dx://localhost 下正常，无控制台 CSP 报错。

## 3. 真实窗口验证（D:\probe_test\stage7\shell-smoke\）

exe：`dx-shell-smoke.exe`（`s7rs-target\debug\examples\shell_smoke.exe` 复制，约 3.15 MB；MSVC 下 webview2-com-sys 静态链接 WebView2LoaderStatic，无需 WebView2Loader.dll）。WebView2 Runtime 本机已装：HKLM WOW6432Node EdgeUpdate Clients {F3017226-…} pv=159.0.4402.55。

| 脚本 | 验证内容 | 结果 |
|---|---|---|
| smoke.py | 真实前端渲染、条款弹窗点击(969,540)→act acceptTerms（新前端 + 原生标题栏：无 #btnMin/#btnMax/#btnClose、#tb 页内头部）、WM_CLOSE→退出 0 | PASS（截图 shell_window.png / shell_window_after_click.png） |
| session_hook.py | DX_SMOKE_STREAM=1：act autoStream、tray icon ready；FindWindowW hook/tray 窗口存在；SendMessageTimeoutW(WM_QUERYENDSESSION)→lresult=1；PostMessageW(WM_ENDSESSION,1,0)→shutdown requested: PowerOff→save_geometry→shutdown reason=PowerOff→message loop destroyed→exit 0 | PASS |
| dbg_ask_timeout.py | DX_SMOKE_CLOSE=ask；WM_CLOSE→15s 超时→ui_event HiddenToTray→window hidden to tray（仅一次）；进程存活 | PASS（smoke_ask_timeout.log） |
| single_instance.py | 第二实例 exit 0（0.01s）、已有窗口置前；WM_CLOSE→退出 0 | PASS |
| ask_flow.py | 步骤：WM_CLOSE 弹 askClose 真实模态截图 | ask_close_modal.png（「关闭 DroidExtend / 要把窗口收进托盘（投屏继续），还是直接退出？/ 记住这个选择 / 取消 / 收进托盘 / 退出」） |
| ask_flow2.py quit | click 退出(816,507) → shutdown requested: Quit → save_geometry → shutdown reason=Quit → message loop destroyed → exit 0 | PASS（smoke_ask_quit.log；无 "act quit" 日志属预期——quit 由 dx-shell 处理不经 backend.act） |
| ask_tray_dbg.py | click 收进托盘(714,507) → save_geometry → ui_event HiddenToTray → window hidden to tray；IsWindowVisible=0；进程存活 | PASS（smoke_ask_tray2.log，ask_before_tray2.png / ask_after_tray2.png） |
| theme_probe.py / theme_probe2.py / theme_test.py | 点齿轮(1243,63) 设置-画面（8 导航：画面/编码与画质/设备/启动与退出/通知/外观/使用说明/关于）→ 点外观(79,389)（颜色 跟随系统/浅色/深色）→ 点浅色(503,200) → act set payload={"field":"theme","value":"light"} → theme now dark=false → apply_theme；截图浅色、像素 (245,247,250)=#F5F7FA | PASS（theme_settings.png / theme_look.png / theme_light.png；smoke_theme.log） |

测试脚本激活注意：SetForegroundWindow 常被系统拒绝导致 DSH 窗口盖住被测窗口、坐标点偏；脚本 click() 先 `SetWindowPos(hwnd, HWND_TOPMOST(-1), SWP_NOMOVE|SWP_NOSIZE|SWP_SHOWWINDOW=0x0001|0x0002|0x0040)`+BringWindowToTop+SetForegroundWindow 再点击。坐标均相对窗口左上角（含标题栏，DPI-aware）。

## 4. 已修 bug / 关键教训
1. **tao 0.38 空闲不唤醒**：ControlFlow::WaitUntil 的 process_control_flow 只在 tao 的 WM_PAINT 路径（event_loop.rs:1035、2306）被调，空闲后 stuck 在 GetMessageW → poll_channels 从不执行 → WM_ENDSESSION/tray/ask 超时失效。修复：EventLoopBuilder::<ShellUserEvent>::with_user_event() + 50ms `dx-shell-wake` 线程 proxy.send_event(ShellUserEvent::Wake)；closure 在 UserEvent(Wake) 与 CloseRequested 时 poll；ControlFlow::Wait（不再用 WaitUntil）。
2. **RefCell 重入 panic**：WebView2 EvaluateScript / ShowWindow 会同步泵 Win32 消息并重入 tao closure；while handle_ipc 持有 state.borrow_mut() 时 closure 末尾 state.borrow() panic（"RefCell already mutably borrowed"）。修复：closure 全部 try_borrow_mut/try_borrow，CloseRequested 记 pending_close 于下个 Wake（≤50ms）处理。
3. **ask 超时双隐藏**：前端 askClose 15s 定时器 win("tray") 与 shell 15s watchdog 同时触发；修复 WinAction::Tray 先 on_tray_chosen() 置 Idle。
4. **winhook 单测并发竞态**：两测试同时注册同名窗口类 RegisterClassW failed；测试加静态 Mutex 串行；生产仅一个 SessionHook。
5. **file:// 下 IPC 不通**：必须 with_custom_protocol + with_url("dx://localhost/index.html")（wry apply_uri_work_around 转 http://dx.localhost/...）。
6. eval JS 中只用 ASCII 选择器/标识符（原生日志写入中文经 eval 出现乱码，曾致按中文 textContent 查找失败）。
7. wry WebView 非 Clone → 用 `Rc<RefCell<Option<WebView>>>` 捕获进 ipc_handler 后回填；tao WindowExtWindows::hwnd() 返回 isize。
8. cargo 在 pwsh 下 stderr 进度会致假 exit 1，以 "Finished" 行为准。

## 5. 未验证（UNVERIFIED）项
1. **DWM 暗色标题栏视觉**：DwmSetWindowAttribute(20/19) 返回 S_OK（hr=0），但本机 HKCU\...\Themes\Personalize\ColorPrevalence=1（标题栏启用系统强调色），标题栏像素恒为强调蓝 (10,81,131)，无法目视确认暗/亮跟随；需在 ColorPrevalence=0 机器复验。ADR-010 兜底已记录。
2. **托盘图标外观与菜单交互**：NIM_ADD 成功、tray 窗口存在、Icon 用 IDI_APPLICATION；但未通过真实鼠标点击托盘图标/右键菜单验证 Show/Exit（代码路径与单测覆盖消息映射）。
3. **真实 Windows 关机/注销流程**：仅以外部脚本向隐藏 hook 窗口发送 WM_QUERYENDSESSION/WM_ENDSESSION 验证，未实际关机；也未验证 tao 自身对 WM_ENDSESSION 的处理（event_loop.rs:2354 直接 exit(0)）。
4. **多显示器/不同 DPI 缩放/Windows 10**：仅本机 125% 单屏（窗口逻辑 1000x640 → 物理 1268x847）验证。
5. **WebView2 Runtime 缺失**：未验证无 Runtime 时的报错文案/安装引导（本机已装 159.0.4402.55）；WebView2 固定版本分发不考虑。
6. **release 构建、dx-app gui 集成、安装目录部署、UAC 提权**：未验证（dx-shell 仅 dev profile 示例验证）。
7. **自动启动/单实例与安装器/更新**：不在 dx-shell 范围（dx-app）。
8. **拖动/双窗口动画/最大化状态保存恢复**：save_geometry 已记录 maximized 字段但恢复时尚未设置 maximized 状态（窗口 restore 正常）。
9. **前端 CSP 控制台**：无法直接读 WebView 控制台（devtools 关闭）；通过页面功能正常与 JS error 上报未触发间接判断。
10. **tray-icon crate**：未采用（手写 Shell_NotifyIconW）；wry/tao 的 release 构建未测。

## 6. 与 dx-app（stage7-app-dev）对齐清单
- 构造 `dx_shell::GuiOptions { minimized, stream, data_dir: Some(<数据目录>\webview2), config_path }` 并调用 `dx_shell::run_gui(options, Box::new(backend))`（必须主线程）。
- snapshot 字段集合与旧 core.py 一致：version, statText, device, note, dot, metrics{cap,send,phone,lat}, display, gpu, summary, streaming, busy, form{...}, driver, terms, ask, update, upd{state}, updMsg, error, lang（参考 examples/shell_smoke.rs:45-78）。
- `appearance()` 返回当前生效主题（theme 设置 + OS/auto 解析），act("set","theme") 必须在 backend.act 里即时更新 settings 并返回 Bool(true)，dx-shell 见到 true 才 apply_theme；theme_class_script 已切 body.light。
- `allowed_dir_roots()` 返回 canonical 化目录（install root、data/config dir）；open_dir 的 path 先在 dx-shell 侧 canonical 校验。
- `close_action()` 返回 settings.close_action（Quit/Tray/Ask，默认 Ask）；act("set","closeAction") 持久化后下次读取生效。
- 启动 stream：dx-shell 调 `act("autoStream", {})`，dx-app 需实现旧 --stream 语义（autoStream 开/条款/autoStreamWait/手机连接/可取消）。
- backend.act 对未实现的 act 返回 ActReply::Unimplemented("actName")（**不要返回 Bool(false) 静默失败**）；checkUpdate/installUpdate 按 lead 决策显式 Unimplemented + 前端可重试/手动下载提示（ADR-008 留阶段 9）。
- shutdown(reason)：停止会话、按设置释放 VDD/显示、保存状态；PowerOff 走 2s 快路径。
- 日志：shell_log(level, message) 追加到 dx-app 日志缓冲供 logs(since) 返回。

## 7. 回滚
- 所有改动限于 `rust/dx-shell/**`（+ 本目录 tmp 文档）；不触碰主工作树、其他 crate、Cargo.lock 以外的文件；回滚 = 丢弃 stage7-rust 分支 dx-shell 改动或还原 `rust/dx-shell` 骨架。beta.8 默认宿主仍 pywebview，Rust GUI 仅 dx-app gui opt-in，回滚不影响旧路径。

## 8. 04:30–05:07 增量（真机流式 + 真窗 bug 修复 + 冻结）
### 8.1 新修 bug
- **窗口几何漂移**（实机发现：data4 每次重启 +18×47）。根因：`save_geometry` 存 `GetWindowRect` outer 尺寸，恢复时 `WindowBuilder::with_inner_size` 当 inner 用。修 `gui.rs`：新增 FFI `Point/WindowPlacement/GetClientRect/GetWindowPlacement/GetWindowLongPtrW/AdjustWindowRectEx`、`inner_geometry(normal, frame_w, frame_h) -> Option<WindowGeometry>`；非最大化用 win−client 边框差，最大化用 `GetWindowPlacement.rc_normal` + `AdjustWindowRectEx(style,0,ex_style)`；新增单测 `geometry_stores_inner_size_and_normal_position`。真窗验证：t7k_geom.py 两次重启 rect 均 `(320,320)-(1642,1308)=1322x988`，saved window 恒 `1304x941+320+320`。
- **doc 版本行**（app-dev）：关于/使用说明 显示 v2.4.9 → 改为 `dx_core::VERSION` 动态 + 日期 2026-12-19；真窗核对 PASS（t7m_changelog.png 关于 modal「版本 v3.0.0-beta.6  (2026-12-19)」；t7n_manual_modal.png 使用说明首行「DroidExtend 使用说明   v3.0.0-beta.6」）。注意：关于页链接区的「使用说明」按钮是外链 `open_url`（打开 GitHub README），真正 manual reader 在 设置→使用说明→打开使用说明。
### 8.2 真机流式（mirror 模式）验证 PASS
测试目录 `D:\probe_test\stage7\dx-app-gui`（data4，带 adb + dist/DroidExtend.apk + tools/ffmpeg；settings mode=mirror encoder=libx264）。链路：开始投屏→连接手机→更新手机 App 2.4.9(65)→3.0.0-beta.7(72)→启动编码→gdigrab 采集已开始 1920x1080@60 / 编码器 libx264→手机 first frame rendered to the surface；运行中 set(touch)→触摸通道监听 127.0.0.1:27184/触控已开启；发测试通知成功；WM_CLOSE→askClose→收进托盘→窗口隐藏、采集/日志继续、第二实例 exit 0.05s 并恢复窗口；停止→触摸通道已停止/会话已停止；退出→已撤掉 adb 端口转发并关掉 adb 服务/收尾完成，退出。
UNVERIFIED（见 report.json limitations）：extend/VDD（本机 MttVDD Error + 触发 UAC 安全桌面，非提权会话无法放行；ddagrab+NVIDIA nvenc 在 AMD iGPU 采集失败属环境问题→改用 x264+gdigrab 验证成功）；真实系统关机广播（只注入 hook WM_QUERYENDSESSION/WM_ENDSESSION）；DWM 暗色标题栏视觉（ColorPrevalence=1 强调色覆盖，S_OK 但视觉未证）；托盘菜单鼠标点击；多屏/多 DPI；无 WebView2 降级；release/发版。
### 8.3 冻结与产物
- 冻结 exe：`D:\probe_test\stage7\dx-app-gui\dx-app.exe` 8,319,488 B，mtime 2026-12-19 04:57:29，SHA256 `86F667134504E79D0258CB495F0594A70B176E6A0558F6160C1C4300E4BBB56C`（`cargo build -p dx-app --offline`，含 dx-shell 几何修复 + app-dev doc 修复）。
- 证据与哈希清单：`tools/tmp/stage7-gui/report.json`（本目录）；截图归档 `tools/tmp/stage7-gui/screenshots/`（53 张，3.9 MB；原始 77 张在 `D:\probe_test\stage7\dx-app-gui\`）。
- dx-shell 源码 SHA256（冻结）：见 report.json `frozen_artifacts.dx_shell_sources`；web 资源 SHA 与 s7fe 同步版一致（index F157C69C…、app AC58E7DC…、style 2AFF5244…）。
### 8.4 遗留观察
- **GAP-1**：真机流式收进托盘时日志未见「窗口已隐藏到托盘，触控输入已释放。」（`rust/dx-app/src/cli/gui.rs:2712-2713` 仅在 `release_input()` 返回 Ok(true) 时记录）；隐藏后流式与日志继续、第二实例可恢复；输入释放日志行未观测到（不阻塞冻结，建议在 report 限制中保留）。
- 真机上 adb server 重启会弹 Windows 防火墙对话框（公共/专用网络），会遮挡自动化点击；属环境行为非应用缺陷。
- dx-app 日志启动行仍显示 «DroidExtend v3.0.0-beta.6 启动»：`dx_core::VERSION` 尚未 bump（发版步骤，不在本阶段范围）。
