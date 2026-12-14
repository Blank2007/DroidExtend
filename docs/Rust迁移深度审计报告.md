<p align="center">
  <b>简体中文</b> · <a href="RUST_AUDIT.en.md">English</a>
</p>

> **归档状态**：这是 2026-12-14 对 `main` 分支 `5bcd20d`（v2.4.9）的只读审计报告；阶段 0 入库到 `rust-rewrite` 分支。正文内容未改，仅按 docs 门禁统一为 LF 并去除行尾空白。英文版见 [RUST_AUDIT.en.md](RUST_AUDIT.en.md)。

# DroidExtend Rust 重写：现有代码深度审计与收益评估报告

**审计对象**：`D:\dsh projects\droid-extend`，版本 **2.4.9**，`HEAD 5bcd20d`（`2.4.9 —— 拔掉线，别再退出`），分支 `main`，工作区干净。
**审计时间**：2026-12-14。
**任务依据**：你提供的《DroidExtend_Rust重写_AI编程方案与提示词》与《DroidExtend_Rust重写_深度审计补充提示词》（只授权审计与建议）。
**审计方式**：只读静态审计，加上只读验证命令；**没有修改任何文件，没有构建 exe/APK/安装包，没有运行应用、安装器、驱动脚本或设备端到端测试**。
**证据标记**：`[源码确认]`＝源码可直接证实；`[源码推断]`＝由调用路径/控制流推断；`[需实机验证]`＝静态无法确认，必须真机或运行时采集。除特别说明外，本文所有性能数字均为**仓库历史记录**，不是本次实测。

---

## 1. 执行摘要与结论

### 1.1 是否建议重写、具体范围

**建议：是，但要限定范围、采用渐进路线，不是“把整个仓库一次性翻译成 Rust”。**

| 项目 | 结论 |
|---|---|
| **重写范围** | **Windows 主机端业务核心**：入口/生命周期、配置与路径、ADB/设备管理、通信协议与会话、虚拟显示器编排、采集/编码进程编排、触摸反控与注入、GUI 宿主与桥接、更新/安装/卸载、构建发布工具 |
| **最终目标** | 按你已确认的方向，**最终不保留 Python 运行时和 Python 开发工具脚本**；`release.py`、`android/build.py`、`provision2.py` 由 Rust `xtask` 取代（PS/bat 驱动脚本保留） |
| **继续保留（不重写）** | Android Java 客户端、Windows 虚拟显示驱动 `MttVDD`、FFmpeg/NVENC 等编解码组件、前端 HTML/CSS/JS、Inno Setup 安装器、ADB 可执行文件 |
| **有条件保留** | 原生采集器 `DroidCapture.exe`（C++ + NVENC）**先作为稳定 sidecar 保留**；是否用 Rust 重做 DDA/NVENC 采集，放到阶段 5 在基准数据之后决定，不能预先承诺收益 |
| **推荐路线** | **路线 B：分模块渐进迁移，旧 Python 主机作为对照 oracle 与回滚路径，逐阶段替换，最终在阶段 10 移除 Python**（见 §8） |
| **先决条件** | 先完成 **阶段 0 基线与冻结**：可复现的性能基线、协议/配置/功能兼容清单、未决问题决策；在此之前不写替换代码、不删除任何现有实现 |

**不纳入本次重写范围的组件**：

- **Windows 虚拟显示驱动**：继续用 `MttVDD` 驱动与现有 `tools/vdd` 资产，Rust 只通过明确边界调用 PnP/安装/卸载逻辑，重写驱动本身风险极高、收益低。
- **视频编解码器**：NVENC、FFmpeg、Android MediaCodec 是成熟原生组件，重写它们既不现实也不会自动带来低延迟。
- **Android 系统 API/UI**：MediaCodec、Surface、Activity 生命周期、输入分发都是 Android 平台约束，保留 Java 客户端；仅在必要时做协议兼容或后台保活的小改动。
- **前端资产**：`host/webui/web/` 的 HTML/CSS/JS 可基本原样复用，只替换宿主和传输层；不要同时重写 UI 与宿主。

### 1.2 为什么建议重写，但不建议“快而全”

**当前最严重的问题不是“Python 慢”，而是生命周期、并发状态机、配置兼容、更新/卸载、可观测性和可复现性。** 这些恰好是 Rust 的类型系统、所有权、`Result`、RAII 与强模块边界能系统性改善的：

1. **启动/停止/退出/恢复状态机存在多处竞态与兜底缺口**：`Core.start/stop` 无守卫、`Session.start_stream` 不回收旧 server/pump、`_lastrun_done` 初始已置位使 20 秒等待失效、退出等待 30 秒可能截断清理、关闭异常路径不会真正退出（证据见 §6 H2）。
2. **虚拟屏 fast 路径硬编码 `ROOT\DISPLAY\0001`**，第三方虚拟适配器存在时可能禁错设备、漏禁自家设备（§6 H1）。这是面向真实机器的稳定性问题，与语言无关，但 Rust 重写时应当把“按 HardwareIds 识别归属”作为不可妥协的契约。
3. **自更新不验签、安装结果不可观测、失败仍重启旧版且无提示**；更新是管理员权限链，完整性/可观测性不足（§6 H3）。
4. **触摸反控存在运行时开关失效、断开/托盘隐藏不释放、未认证本地端口、多连接竞态**（§6 H5/H6）。当前进程以管理员权限运行，27184 端口允许本机任意进程注入鼠标事件，属于本地攻击面，不能以“localhost 就安全”对待。
5. **旧数据迁移链断在废弃 Tk 入口**，新 WebUI 不执行迁移；卸载会删除应用数据目录（含发布 token），却不清理自启动项（§6 H7）。
6. **视频发送路径在共享 socket 上并发改 timeout 并阻塞 `send`**，大关键帧/慢链路下存在阻塞或误断风险（§6 H4）；延迟口径本身也不完整（§4、§10）。
7. **配置、主题、自启、预发布排序、文档门禁**：能由 Rust 的 schema/类型/单一真源从根上减少，而不是继续补丁。

**但必须明确：Rust 不等于低延迟。** 当前视频端到端路径的耗时主要在 D3D 采集/NVENC 编码、USB/adb reverse 传输、Android MediaCodec 解码与合成、vsync。Python 编排层在发送队列、读取/打戳和线程调度上确有可优化点，但**尚未有隔离测量证明它是主要瓶颈**。`DroidCapture` 是 C++、解码是 Java/MediaCodec，把它们保持原样时，Rust 重写主机层不会改变这些环节的物理下限。因此：**性能收益必须通过 §10 的基准测量验证，不能作为重写的既定承诺。**

### 1.3 本次审计最重要的发现（按严重度）

| 级别 | 发现 | 证据 |
|---|---|---|
| **H1** | `--fix-display`、关机 fast 清理、启动自愈可能硬编码禁用 `ROOT\DISPLAY\0001`；MttVDD 实例号不固定，第三方虚拟屏（MuMu/Parsec/GameViewer 等）可能占用 0001 | `host/webui/repair.py:26-31,86-93`、`host/vdd.py:1267-1318`、驱动 INF 无固定实例号 |
| **H2** | 启停/退出并发与清理缺口：无启停守卫、旧 pump/server 可能存活、`_lastrun_done` 早已置位、自愈与开始竞态、更新 `skip_vdd_off` 被 `shutdown` 绕过 | `host/webui/core.py:115-116,835,1178-1229,1276-1284,1316-1363`、`host/session.py:934-962`、`host/server.py:147-155` |
| **H3** | 自更新仅靠同一 GitHub 渠道的 SHA-256，无签名；安装器 JS 只写日志，失败仍重启，180 秒超时仍继续；README 的“两处校验都对上”与实现不符 | `host/update.py:213,299-400,403-500`、`host/webui/core.py:804-851` |
| **H4** | 视频发送线程在阻塞 socket 上 `conn.send`，同时上行线程修改同一 socket timeout；大帧/慢链路可阻塞或误断 | `host/server.py:250-274,371-400` |
| **H5** | 触摸：运行中取消勾选不生效；`TouchServer.stop` 不关闭已连接客户端；多连接共享无锁 Injector；托盘隐藏不释放按键；NOTICE 类型不匹配永不显示 | `host/webui/core.py:151-155,378-394`、`host/webui/bridge.py:83-87,319-335`、`host/touch.py:401-464,603-612` |
| **H6** | 管理员进程 + 未认证 localhost:27184 允许本机进程注入鼠标；桥接 `open_url/open_dir` 无白名单、页面无 CSP | `host/touch.py:431-444`、`host/webui/bridge.py:101-109`、`tools/release.py:304-309` |
| **H7** | 旧数据迁移链只在废弃 Tk 入口调用；卸载删除全部应用数据含 `github.token`，却不删开机任务/Run 项 | `host/settings.py:31-43`、`host/paths.py:104-169`、`host/app.py:4810-4814`、`tools/installer/DroidExtend.iss:214-257` |
| **H8** | 断链恢复依赖 `put()` 写失败或新 accept，`capture=None` 时 `_tick` 不运行；APK 更新询问超时语义与注释相反，无人值守最多阻塞 300 秒 | `host/server.py:237-276,402-435`、`host/session.py:1211-1246,1386`、`host/webui/core.py:160-185` |

**结论：不建议跳过审计直接写 Rust；也不建议“只修关键问题”作为终点。** 推荐路线 B：先把旧版作为可运行基线并冻结契约，再按模块迁移，每个阶段可回滚、可对照、可验收；最终达成 Windows 主机端核心 Rust 化并移除 Python。

---

## 2. 仓库实际结构与技术栈

### 2.1 目录与代码规模（实测）

仓库根：`D:\dsh projects\droid-extend`（remote `Blank2007/DroidExtend`，`main` 分支，最新 tag `v2.4.9`，无 `rust-rewrite` 分支、无 `rust/` 目录，工作区干净）。

| 区域 | 规模/内容 | 关键事实 |
|---|---|---|
| **host/**（含 `webui`） | 38 个 `.py`，约 **22,612 行 / 990 KB** | 最大为旧 `host/app.py` 4,874 行 / 234 KB，**全仓无 import，属于遗留 Tk 实现**；当前入口 `host/webui/main.py` 697 行；`host/session.py` 1,654 行、`host/webui/core.py` 1,397 行、`host/capture.py` 1,385 行、`host/vdd.py` 1,330 行、`host/webui/window.py` 1,041 行、`host/win_display.py` 764 行、`host/touch.py` 612 行、`host/adb.py` 561 行、`host/update.py` 538 行 |
| **host/webui/web/** | 3 个文件，1,344 行 / 59 KB | `index.html` 117 行、`app.js` 896 行、`style.css` 331 行；纯静态、无构建工具链、无远程资源、无 CSP |
| **android/** | 15 个 `.java`，约 **5,253 行 / 213 KB** | `MainActivity` 1,510 行、`VideoDecoder` 1,043 行、`StreamClient` 624 行、`HudView` 502 行；另有 `InputQueueTest.java` 197 行；`AndroidManifest.xml` 中 `versionCode=65`、`versionName=2.4.9`、minSdk 21、targetSdk 34；**无 Gradle**，靠 `android/build.py` 手工调 aapt2/javac/d8/zipalign/apksigner |
| **tools/** | 发版/工具/原生/驱动/安装器/离线 SDK 等 | `tools/release.py` 502 行；`tools/provision2.py`；`tools/native/DroidCapture.cpp` 1,624 行 + 预编译 `DroidCapture.exe` 221,696 B；`tools/vdd/vdd25/VirtualDisplayDriver`（MttVDD 驱动、inf、xml、cat）；`tools/installer/DroidExtend.iss` 257 行；`tools/sdk/` 被 `.gitignore` 忽略；`tools/tmp/` 被忽略 |
| **tests/** | 4 个文件、483 行 | `test_touch.py`、`test_cursor.py`、`test_update.py`；实测 `python -B -m unittest discover -s tests -t . -v`：**Ran 28 tests in 0.574s, OK** |
| **docs/** | `HUAWEI.md` / `HUAWEI.en.md` | 文档仅两份；主 README、开发日志、CHANGELOG 在仓库根 |
| **CI** | `.github/workflows/ci.yml`（185 行） | Windows runner、Python 3.12：compileall、unittest、三处版本一致、硬编码路径扫描、PS 语法；Android job 只做 aapt2/javac + InputQueueTest，**不跑 `android/build.py`，不构建 exe/安装器/驱动/原生** |

### 2.2 实际运行时技术栈

| 层 | 技术 | 证据/状态 |
|---|---|---|
| 主机语言 | Python 3（本机 3.14.7；CI 固定 3.12；无 requirements/pyproject 锁定） | `host/webui/main.py` 为唯一入口 |
| GUI 宿主 | pywebview 6.2.1 + WebView2（本机 WebView2 Runtime 158.0.4370.61） + pythonnet 3.2.1/CLR | 为了空格安装路径做了大量 DLL/CLR 适配；`Bridge.__dir__` 是规避 pywebview 递归遍历 .NET 对象的补丁（[bridge.py:31-49](</D:/dsh projects/droid-extend/host/webui/bridge.py#L31-L49>)） |
| 窗口壳 | 自写 Win32 无边框窗口 + GDI 标题栏 + region 挖洞 + DWM | `window.py`、`caption.py`；不是 README 所称“全原生标题栏” |
| 打包 | PyInstaller 6.22.3（onedir + `--uac-admin`，内嵌 `web/`、CLR 依赖） | 构建参数在 `release.py:302-321`；无 exe 版本资源 |
| 安装器 | Inno Setup 6（ISCC 固定路径 `%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe`） | `.iss` 为 Windows 安装包真源 |
| 视频采集/编码 | 默认 native：`DroidCapture.exe`（C++17 + DXGI Desktop Duplication + D3D11 VideoProcessor + NVENC）；回退 ffmpeg `ddagrab`/`gdigrab` + NVENC/AMF/QSV/x264/x265/SVT-AV1 | 见 §4；`DroidCapture.cpp` 依赖仓库中**不存在**的 `nvEncodeAPI.h`，无编译脚本，原生不可复现构建 |
| 手机端 | Java（Android API 21–34），MediaCodec 硬件解码 + SurfaceView + 自绘 HUD，无 Service/前台服务/开机接收器 | `AndroidManifest.xml` |
| 虚拟显示驱动 | 第三方/自维护 `MttVDD`（`Root\MttVDD`，模式表 `C:\VirtualDisplayDriver\vdd_settings.xml`，上限 90 模式） | `vdd.py`、`win_display.py`、`tools/vdd`、`tools/vdd_install.ps1` 等 |
| 设备通道 | 随包 `adb.exe`；`adb reverse tcp:27183`（视频）/`tcp:27184`（触摸） | 主机监听 127.0.0.1；手机主动连接 |
| 更新 | GitHub Releases API + 资产 `DroidExtend-Setup-<ver>.exe` + `apply_update.ps1` + Inno 静默安装 | 未签名；见 §6 H3 |
| 环境现状 | **本机未安装 Rust 工具链**（`rustc`/`cargo`/`rustup` 均不存在，`~/.cargo` 不存在）；存在 MSVC 2022（`D:\msvc2022`）；PATH 无 `g++/gcc/cl`；WebView2、Inno Setup 6 已装 | 实测；阶段 1 前必须准备工具链 |

### 2.3 边界、耦合与循环依赖

- **边界**：`host/` 与 `android/` 通过两条 TCP 协议交互（视频 27183、触摸 27184），通过 `adb reverse` 暴露；Android 与主机之间**没有**共享库或本地进程调用。
- **主机内部依赖方向**（无 Python 导入循环）：`main` → `window`/`repair`/`core`/`bridge`；`bridge` → `core`/`window`（惰性 `notify`/`tray`/`autostart`/`update`）；`core` → `session`/`settings`/`paths`/文档与界面辅助（惰性 `adb`/`vdd`/`repair`/`privacy` 等）；`session` → `server`/`capture`/`touch`/`apkver`/`cursor_learn`/`win_display`（惰性 `adb`/`vdd`）。
- **现实耦合点**：`session.py` 同时编排 ADB、显示、采集、服务、触摸、APK、恢复；`capture.py` 兼做后端选择/参数拼装/进程管理/Annex-B 切分/队列/打戳；`DroidCapture.cpp` 兼做 DDA、色彩转换、光标合成、NVENC、stdout 输出、stdin 关键帧、统计；`StreamClient.java` 兼 socket/握手/时钟/统计；`VideoDecoder.java` 兼 CSD、关键帧、队列、PTS、渲染、延迟。这些是 Rust 拆分时的主要“切缝”，也说明重写应围着模块边界做，而不是逐文件翻译。
- **跨进程/跨线程**：UI 线程（Win32/WebView2）通过 `Bridge` 暴露 RPC；`Bridge` 将重活交给 daemon 线程；`Session` 的 pump、capture-boot、`_keep_link`、`_tick`、`dx-lastrun`、`dx-probe` 等均在线程中；`server` 有 accept/uplink/发送线程（发送实际上在 pump 线程）；`touch` 有 accept/每连接读/看门狗线程。共享状态多为无锁或单锁，见 §6。
- **遗留/死代码**：`host/app.py`（旧 Tk 界面，4,874 行）无 import；`host/privacy.py` 顶层仍 `import tkinter/theme/ui_kit`，被 WebUI 通过 `terms_pending` 间接加载；`host/theme.py`、`host/ui_kit.py`、`host/frameless.py`、`host/anim.py`、`host/tray.py`、`host/applog.py`、`host/notify.py` 中部分仍被新路径使用，不能整体删除；`vdd.set_count`、`install_cmd`、`uninstall_cmd`、`autostart.task_command`、`window.py` 旧拖动循环、`_native_band` 等已死或半接线。

### 2.4 工程与文档现状（影响重写验收）

- **版本真源分散三处**（`host/version.py`、`tools/installer/DroidExtend.iss`、`AndroidManifest.xml`），CI 只校验三者 `versionName` 一致；`versionCode` 递增、`APP_DATE`、changelog、release notes、产物与 HEAD 一致性未校验。
- **发版脚本 `release.py`**：`--dry-run` 在读取 token/git 之后才判断（[release.py:384-392](</D:/dsh projects/droid-extend/tools/release.py#L384-L392>)），无 token 时无法 dry-run；`set_version` 在构建前就改文件；`git add -A`；同名资产直接 skip；notes 正文追加 `### 校验` 可能与已有章节重复；无产物/签名校验（§6 M11）。
- **安卓构建**：`android/build.py` 依赖仓库外 `tools/sdk` 与固定 R8 jar；keystore 缺省时自动生成随机 RSA 密钥且密码硬编码；CI 不构建签名 APK。
- **原生构建不可复现**：`DroidCapture.cpp` 第 41 行 `#include "nvEncodeAPI.h"`，仓库无该头文件、无构建脚本/命令（`tools/native/build.log` 为 0 字节），仅有 221,696 B 预编译 exe；README 称“单文件 C++17”，未给 MinGW 编译方式。
- **文档漂移（实测）**：
  - README 仍写 `DroidExtend-Setup-2.4.6.exe` 和“41 MB”（[README.md:53](</D:/dsh projects/droid-extend/README.md#L53>)、[README.en.md:58](</D:/dsh projects/droid-extend/README.en.md#L58>)）。
  - `开发日志.md` 最后一个版本章节是 **2.4.2**（[开发日志.md:5290](</D:/dsh projects/droid-extend/开发日志.md#L5290>)），`CHANGELOG.en.md` 同为 **2.4.2**（[CHANGELOG.en.md:5649](</D:/dsh projects/droid-extend/CHANGELOG.en.md#L5649>)）；**2.4.3–2.4.9 没有独立章节**，2.4.9 只在正文提及（[开发日志.md:5714](</D:/dsh projects/droid-extend/开发日志.md#L5714>)）。
  - README 说“1.9.3 起不再积压就跳下一个关键帧”（[README.md:533-538](</D:/dsh projects/droid-extend/README.md#L533-L538>)），但 2.4.9 仍有 `STALE_SKIP_US=120000` 与输入满 3 次触发的 `skipToNextKey`（[StreamClient.java:407-409](</D:/dsh projects/droid-extend/android/src/com/droidextend/StreamClient.java#L407-L409>)、[VideoDecoder.java:626-637](</D:/dsh projects/droid-extend/android/src/com/droidextend/VideoDecoder.java#L626-L637>)）。
  - README 说时间戳是“抓帧时打上”、延迟是“主机发出→真的上屏”（[README.md:336-340](</D:/dsh projects/droid-extend/README.md#L336-L340>)），源码实际是 **reader 读到编码字节时打戳**、终点在 `releaseOutputBuffer` **调用前**（见 §4）。
  - `tools/latency.py` 仍在过滤旧字段 `latency_avg_ms`（[latency.py:97-103](</D:/dsh projects/droid-extend/tools/latency.py#L97-L103>)），当前手机输出的是 `latency_p50_ms`/`latency_p90_ms` 等（[StreamClient.java:574-588](</D:/dsh projects/droid-extend/android/src/com/droidextend/StreamClient.java#L574-L588>)），正常跑通常抓不到 `perf` 行。
  - README 仍称 `server.py` 有“帧队列 + 丢帧策略”，实际 `put()` 是同步直写（[server.py:402-435](</D:/dsh projects/droid-extend/host/server.py#L402-L435>)）。
  - 这些说明：**重写前必须先冻结“事实清单”和文档真源**，否则新旧对照会出现“文档对、代码错”或反之的误判。

---

## 3. 核心模块和端到端数据流

### 3.1 启动、运行、关闭

**入口**：[host/webui/main.py](</D:/dsh projects/droid-extend/host/webui/main.py>)（无 argparse）。

1. `--fix-display` 在加载 CLR/WebView2 之前处理，调用 `webui.repair.fix_display()` 后退出（[main.py:110-123](</D:/dsh projects/droid-extend/host/webui/main.py#L110-L123>)）。
2. 把 stdout/stderr 重定向到程序目录 `logs/boot.log`（不可写回退 `%TEMP%`），安装 `sys.excepthook`（[main.py:33-88](</D:/dsh projects/droid-extend/host/webui/main.py#L33-L88>)）。
3. CLR/pythonnet 与 WebView2 DLL 适配、WebView2 注册表探测（[main.py:126-389](</D:/dsh projects/droid-extend/host/webui/main.py#L126-L389>)）。
4. 单实例互斥量 `Local\DroidExtend.SingleInstance`；已有实例则按标题+尺寸查找窗口并激活（[window.py:287-340](</D:/dsh projects/droid-extend/host/webui/window.py#L287-L340>)）。
5. 构造 `Core`（启动 `dx-lastrun`、`dx-probe`、`dx-tick` 三个线程；[core.py:108-121](</D:/dsh projects/droid-extend/host/webui/core.py#L108-L121>)）→ `Bridge` → 以隐藏模式创建 pywebview 窗口 → `webview.start(...)`。
6. `after_start`：等 HWND（`sleep(1.2)` + 最多 50×0.2s 查找）、包装 `Win`、注册 `WM_QUERYENDSESSION` hook、DWM 深色、GDI 标题栏与 region 挖洞、恢复几何、显示；之后注册 `window.events.closing`、`core.on_quit`、`start_tray`；处理 `--minimized`、`--stream`（[main.py:587-666](</D:/dsh projects/droid-extend/host/webui/main.py#L587-L666>)）。
7. UI 每 400ms 轮询 `snapshot()` 和增量 `logs()`，没有服务端推送（[app.js:107-117,639-640](</D:/dsh projects/droid-extend/host/webui/web/app.js#L107-L117>)）。

**关闭**：

- X/Alt+F4/任务栏关闭由 pywebview `closing` 事件进入 `Bridge.on_closing`；未退出时一律起 `dx-close` 线程并返回 `False`；由 `close_asked()` 按 `close_action` 决定 `ask`/`tray`/`quit`（[bridge.py:337-376](</D:/dsh projects/droid-extend/host/webui/bridge.py#L337-L376>)）。
- `quit_app()` → `dx-quit` 线程：`stop_tray` → `Core.shutdown()` → `view.destroy()`（[bridge.py:190-226](</D:/dsh projects/droid-extend/host/webui/bridge.py#L190-L226>)）。
- `Core.shutdown()`：`session.shutdown()`；若 `vdd_off_mode=="deep"` 且曾连接/投屏，强制 disable 设备节点；清 adb reverse 并 `kill_server()`；删除 `.dx-running`（[core.py:1257-1300](</D:/dsh projects/droid-extend/host/webui/core.py#L1257-L1300>)）。
- 关机/注销：`WM_QUERYENDSESSION` → `_shutdown_hook` 最多等 2 秒调用 `core.prepare_power_off()` → `repair.release_display(disable_node=True, fast=True)`（[window.py:532-561](</D:/dsh projects/droid-extend/host/webui/window.py#L532-L561>)、[core.py:1231-1255](</D:/dsh projects/droid-extend/host/webui/core.py#L1231-L1255>)）。
- 崩溃/异常退出后，下次启动 `_check_last_run()` 看到 `.dx-running` 就重做 VDD/释放显示（[core.py:1178-1229](</D:/dsh projects/droid-extend/host/webui/core.py#L1178-L1229>)）。
- 关闭流程中的竞态与缺口见 §6 H2/H5/M9。

### 3.2 设备发现、连接、断开、重连

1. `probe_device()` 只跑 `adb devices`，选第一个 `state=="device"`；`find_device()` 失败给出人话原因（[session.py:789-829](</D:/dsh projects/droid-extend/host/session.py#L789-L829>)）。
2. `Core._start_work`：`find_device` → `apply_display` → `prepare_device` → `start_stream`，成功后 `streaming=True`；异常只回 `ready`，不回滚已挂的虚拟屏（[core.py:1324-1346](</D:/dsh projects/droid-extend/host/webui/core.py#L1324-L1346>)）。
3. `prepare_device()`：`adb reverse --remove-all`（会清掉该设备上其他工具的 reverse）→ 重建 27183、27184 两条 reverse → 检查/安装 APK（旧版弹窗确认；`_ask_install` 超时语义见 §6）→ `auto_launch` 时 force-stop 并 `am start`（[session.py:831-931](</D:/dsh projects/droid-extend/host/session.py#L831-L931>)）。
4. `start_stream()`：学习光标 profile → 建 `StreamServer`（绑定 `127.0.0.1:27183`，`SO_REUSEADDR`）→ 置 `capture=None` → 根据 `cfg.touch` 启动 `TouchServer`（27184）→ 启动 daemon pump 线程（[session.py:934-962](</D:/dsh projects/droid-extend/host/session.py#L934-L962>)、[session.py:1211-1246](</D:/dsh projects/droid-extend/host/session.py#L1211-L1246>)）。
5. 手机端 `StreamClient` 连接 27183，发 `DXH1 <面板hz>` 与 `DXP1 <portrait>`，收 `DXS3` 头部（宽/高/fps/hostNowUs/note），建立时钟偏差；再发一遍 hello；随后读 `len + stamp + payload` 喂解码器；每 2 秒回 `DXU1` 统计，屏幕/退出等事件经 `DXL1` 上行（[StreamClient.java:263-347,384-604](</D:/dsh projects/droid-extend/android/src/com/droidextend/StreamClient.java#L263-L347>)）。
6. 主机 `_on_client` 收到连接后发 header 并触发 capture-boot；`_pump_loop` 等 capture 就绪，每轮 `get_units(0.4)` → `server.put(units)` → `_tick()` → `_watch_capture()`。采集卡住 3 秒或进程死亡则 `_recover_capture`；尺寸变化则丢弃客户端让手机重新握手（[session.py:1211-1338](</D:/dsh projects/droid-extend/host/session.py#L1211-L1338>)）。
7. 重连：`_tick` 每 ≥0.75s 调 `_keep_link`；但 `_keep_link` 只在 `server.conn is None` 时运行，重做 `adb devices` 与双向 reverse，正常 2s、退避 6s（[session.py:1365-1438](</D:/dsh projects/droid-extend/host/session.py#L1365-L1438>)）。`conn` 主要靠 `put()` 写失败清空或新 accept 覆盖，uplink EOF 不清（[server.py:237-276](</D:/dsh projects/droid-extend/host/server.py#L237-L276>)）。
8. 手机端断线不退出：`onDisconnected` 只释放 WakeLock；`InputClient` 每 700ms 重连；视频重连由 `startClientOnce` 的读循环失败后重试；退后台不停止（仅 `isFinishing` 时停）。

### 3.3 虚拟显示器创建、配置、销毁

1. **状态识别**：`vdd.status()` 返回 `ready`（适配器存在）/`node`（设备节点存在，`enabled` 看状态）/`staged`/`download`/`missing`；`find_vdd_adapter` 三遍匹配 `id`/monitor `id`/`desc`，并排除 MuMu、Parsec、GameViewer 等外部虚拟屏（[vdd.py:83-216](</D:/dsh projects/droid-extend/host/vdd.py#L83-L216>)）。
2. **安装/卸载/启停**：WebUI 只走 `vdd_install.ps1` / `vdd_uninstall.ps1`（`.bat`/`install_cmd`/`uninstall_cmd` 仅旧 Tk 入口调用，未接线），提权通过 `Start-Process -Verb RunAs` 或 `ShellExecuteExW`，UAC 取消靠 1223/文本识别（[vdd.py:272-393,572-684](</D:/dsh projects/droid-extend/host/vdd.py#L272-L393>)）。`set_enabled` 用 PowerShell PnP 启停节点；`set_enabled_fast` 直接用 `pnputil /disable-device` 跳过枚举，默认不校验结果（[vdd.py:1151-1318](</D:/dsh projects/droid-extend/host/vdd.py#L1151-L1318>)）。
3. **extend 建屏**：`apply_display` 找适配器 → 必要时 `_ensure_vdd_on` → `_match_phone`（按手机物理尺寸与方向匹配分辨率）→ `_fit_size`（模式表没目标尺寸则 `vd.add_resolution` 写 XML 并 `reload_modes`）→ `_put_on_desktop`（多轮 `attach(name, prefer=...)`、必要时 `extend_topology()`、再不行 `restart_device`）→ `_position_for` 算坐标 → `_set_mode_retry` → 校验 `desktop_rect`（[session.py:325-430,451-530,613-719](</D:/dsh projects/droid-extend/host/session.py#L325-L430>)）。
4. **mirror 模式**：不挂虚拟屏，直接选物理屏作为 `target`/`rect`（[session.py:329-343](</D:/dsh projects/droid-extend/host/session.py#L329-L343>)）。
5. **销毁**：`Session.stop` 先停 touch/capture/server，再 `adb.force_stop`；若 `restore_display` 且有 `_display_applied` 则 `wd.detach(name)`；若 `vdd_off` 则按档位关节点（[session.py:1582-1647](</D:/dsh projects/droid-extend/host/session.py#L1582-L1647>)）。`detach` 先清 `_display_applied` 再调用，失败只记日志不重试（[session.py:1629-1638](</D:/dsh projects/droid-extend/host/session.py#L1629-L1638>)）。
6. **清理与自愈**：`cleanup_orphans` 只摘 `is_our_display ∩ live_monitors` 中非主屏项，并拒绝摘掉最后一块屏（[win_display.py:605-668](</D:/dsh projects/droid-extend/host/win_display.py#L605-L668>)）；`--fix-display` 有运行中实例就提示先退出，否则释放显示并禁用节点；启动 `.dx-running` 自愈同理。**fast 路径硬编码 `ROOT\DISPLAY\0001` 的问题见 §6 H1。**

### 3.4 视频与触摸链路

详见 §4（视频）与 §6 H4/H5/M4（触摸）。一句话数据流：

- **视频**：虚拟屏/桌面 → `DroidCapture`（DDA→GPU 转换→NVENC）或 ffmpeg（ddagrab/gdigrab）→ stdout Annex-B AU → `capture` reader `os.read` 打戳 → `StreamServer.put()` 同步写 socket → adb reverse → 手机 `StreamClient` 接收 → `VideoDecoder` MediaCodec → Surface。
- **触摸**：Activity `handleTouch` 识别单指/双指/长按/拖动/双指轻点 → `InputClient` 入 `InputQueue`（MOVE 合并、16ms 节流）→ 9 字节 `<BHHI>` TCP 27184 → 主机 `TouchServer` 读取、连续 MOVE 折叠、双击状态机 → `Injector` `SendInput` 注入 Windows 桌面。

### 3.5 配置、更新、安装与卸载

- **配置**：`paths.data_dir()` 默认程序根目录（源码运行时为仓库根），`%DROIDEXTEND_HOME%` 可覆盖；`settings.json` 44 个白名单键（19 个主键 + 25 个扩展键）；`load` 只做白名单/窄类型转换，损坏文件静默回默认；`save` 原子写（mkstemp + fsync + `os.replace`），但白名单外键直接丢；无 schema 版本/备份（[settings.py:48-217](</D:/dsh projects/droid-extend/host/settings.py#L48-L217>)）。
- **旧数据迁移**：`settings.migrate_legacy`（`~/.droidextend`）、`paths.migrate_old_data_dir`、`paths.clean_old_temp` 仅旧 `host/app.py` 调用（§6 H7）。
- **更新**：启动后约 3 秒自动查一次（需隐私条款已同意，[core.py:434-446,701-719](</D:/dsh projects/droid-extend/host/webui/core.py#L434-L446>)）；正式渠道走 `/releases/latest`，勾选“测试版也算上”走 `/releases?per_page=20`；资产名必须是 `DroidExtend-Setup-*.exe`；校验 SHA-256、HTTPS/GitHub 域名白名单、200MB 上限、MZ 头、`.part` 原子替换；无代码签名；`signature_status` 仅旧 app 调用（[update.py:161-324,338-355](</D:/dsh projects/droid-extend/host/update.py#L161-L324>)）。
- **安装/重启**：写 `apply_update.ps1` 到 `update_dir`，后台 PowerShell 等原 PID 消失（最多 180 秒，超时仍继续）→ Inno `/SILENT /NORESTART /DIR=...` → 重启 exe → 删安装包/脚本；返回成功仅表示脚本已启动；失败无 UI 回传；`core._install_update_work` 未传 `cancel`，无取消按钮（[update.py:377-500](</D:/dsh projects/droid-extend/host/update.py#L377-L500>)、[core.py:804-851](</D:/dsh projects/droid-extend/host/webui/core.py#L804-L851>)）。
- **安装器**：`DefaultDirName={localappdata}\Programs\DroidExtend`、`PrivilegesRequired=admin`、原地升级、`CloseApplications=force`、cn/en 双语；`[UninstallDelete]` 删除 `{app}` 下数据、`updates`、`tools`、`logs`、`_runtime`、`diagnostics`、`%LOCALAPPDATA%\DroidExtend`（含发布 token）；`[UninstallRun]` 只 taskkill + 未接线的 `uninstall-cleanup.txt`；**不清开机任务/Run 项，不卸载驱动**（[DroidExtend.iss:35-257](</D:/dsh projects/droid-extend/tools/installer/DroidExtend.iss#L35-L257>)）。
- **CI**：仅编译/单测/版本一致/路径扫描/PS 语法 + 安卓 aapt2/javac/InputQueueTest；不验证 F5 安装升级、exe/APK 构建、签名、卸载、迁移、更新。

---

## 4. 视频链路专项审计

### 4.1 真实采集、帧格式、编码器与回退路径

| 后端 | 采集 API / 帧格式 | 转换/光标 | 编码 | 适用/回退 |
|---|---|---|---|---|
| **native `DroidCapture.exe`**（C++17，默认优先） | DXGI Desktop Duplication `AcquireNextFrame` → D3D11 BGRA 纹理；每帧 `CopyResource` 到自有背景纹理；仅当桌面内容新鲜时编码，重复帧重编上一张 NV12 | D3D11 `VideoProcessorBlt` 单次 GPU pass：BGRA→NV12（BT.709 full→16-235）、缩放、叠加光标 substream（alpha 混合，形状变化才 `UpdateSubresource`）；**无整帧 GPU→CPU 回读**；3 张 NV12 槽轮转 | NVENC（`nvEncodeAPI`）：H.264 High / HEVC Main；ULTRA_LOW_LATENCY、`frameIntervalP=1`（无 B 帧）、`zeroReorderDelay=1`、`enableLookahead=0`、`repeatSPSPPS=1`；CBR 或 VBR+CQ；VBV 默认 4 帧（`DX_VBV_FRAMES` 可覆盖）；默认无限 GOP（`a.gop==0`），按需 IDR；`t_acq` 只进 NVENC 输入时间戳 | 仅 h264/hevc + NVENC；需要 `DroidCapture.exe` 和 NVENC；失败/超时则由 `capture.start` 回退 ffmpeg。源码/头文件不在仓库，不可复现构建 |
| **ffmpeg `ddagrab`** | `d3d11va=gpu:N` + `ddagrab=output_idx=N:framerate=F:draw_mouse=...`；`select=gt(n,0)` 丢首帧；同尺寸时走硬件帧直送 NVENC（FFmpeg 内部是否额外拷贝不可从仓库证实）；**尺寸不等于目标时** `hwdownload,format=bgra,scale=W:H,format=nv12`，GPU→CPU 往返 | CPU scale + NV12 转换（仅尺寸不等路径） | nvenc（`-tune ll -bf 0 -zerolatency 1 -delay 0`、CBR 或 VBR `-cq`、`-b:v/-maxrate/-bufsize`、`-g`）；也支持 AMF/QSV/x264/x265/SVT-AV1 | 当 native 不可用或编码器不是 h264/hevc 时：`gdigrab` → `ddagrab`；每后端探活 1.2 秒；默认 GOP 1 秒 |
| **ffmpeg `gdigrab`** | GDI 截屏（CPU）→ `-vf fps=F` → `yuv420p` → 编码器（隐式上传） | CPU 全流程 | 同上 | 最后兜底；CPU 占用高 |

**关键参数与证据**（[DroidCapture.cpp:940-1053,1071-1109,1340-1595](</D:/dsh projects/droid-extend/tools/native/DroidCapture.cpp#L940-L1053>)；[capture.py:957-1196](</D:/dsh projects/droid-extend/host/capture.py#L957-L1196>)）：

- 编码回退/选择：`Capture.start` 的顺序为：当 `cfg.encoder == auto` 时，先 native（若为 h264/hevc 且 native 可用）→ ddagrab → gdigrab；否则 gdigrab → ddagrab。`best_encoder` 定义但**没有任何调用**；`apply_to_cfg` 也未归一化编码器；采集进程崩溃后 `_recover_capture` 每次新建 `Capture`，没有“连续失败降级到下一个后端”的策略（`[capture.py:188,1005,1171-1196](</D:/dsh projects/droid-extend/host/capture.py#L1171-L1196>)`、`[session.py:1281-1338](</D:/dsh projects/droid-extend/host/session.py#L1281-L1338>)`）。
- 采集时钟与丢帧：native 在 `AcquireNextFrame` 后取 `t_acq`；若 `t_acq < next_tick`（已错过本次节拍）则立即 `ReleaseFrame` 丢弃该未编码帧；没有新帧时重编上一张 NV12（`repeat`）；`next_tick` 按绝对时间网格推进，超时则跳周期（`DroidCapture.cpp:1398-1405,1472-1485,1561-1566`）。FFmpeg 的 `-vf fps=F` 也会在上游丢帧。
- 颜色与光标：full-range BT.709 RGB 输入，输出 nominal 16-235（[DroidCapture.cpp:1071-1089](</D:/dsh projects/droid-extend/tools/native/DroidCapture.cpp#L1071-L1089>)）；光标由 Win32 `GetCursorInfo` + `PtInRect` 决定是否在输出矩形内，hotspot 对齐、边缘裁剪，作为 VideoProcessor 第二输入流在同一 Blt 混合。

**延迟口径（非常重要，详见 §10）**：当前“端到端延迟”= **主机 reader `os.read` 读到编码输出字节的时刻 → 手机 `releaseOutputBuffer` 调用前取的 `nowUs`**（[capture.py:1303-1345](</D:/dsh projects/droid-extend/host/capture.py#L1303-L1345>)、[VideoDecoder.java:813-838](</D:/dsh projects/droid-extend/android/src/com/droidextend/VideoDecoder.java#L813-L838>)）。它**不包含** DDA 采集、GPU 转换、NVENC 编码、stdout 管道前的延迟，也**不包含** `releaseOutputBuffer` 之后的 SurfaceFlinger 合成/vsync/真正上屏。把本口径的数字说成“抓帧→上屏”或“主机发出→真的上屏”不准确（README 目前如此表述，§2.4）。同一 `os.read` chunk 切出的多个 AU 共用同一个 `stamp`（[capture.py:1343](</D:/dsh projects/droid-extend/host/capture.py#L1343>)），帧率/码率/后端不同会导致误差不同。

### 4.2 CPU/GPU 拷贝与数据流分析

| 路径 | GPU/CPU 拷贝 | 证据等级 |
|---|---|---|
| native | DDA BGRA 纹理 → `CopyResource`（GPU）→ VideoProcessor Blt（GPU，BGRA→NV12 + scale + cursor）→ NVENC 输入（映射 GPU 资源）→ **仅压缩码流经 `LockBitstream` 回读 CPU** → stdout | 源码确认（[DroidCapture.cpp:1429-1452,1489-1538](</D:/dsh projects/droid-extend/tools/native/DroidCapture.cpp#L1429-L1452>)） |
| ddagrab 同尺寸 | 由 FFmpeg 内部处理；仓库未显式 `hwdownload`，但从 README/代码无法证明没有中间转换 | 源码推断 + 需实测（[capture.py:1028-1069](</D:/dsh projects/droid-extend/host/capture.py#L1028-L1069>)） |
| ddagrab 尺寸不同 | 显式 `hwdownload,format=bgra`（GPU→CPU）→ CPU scale+NV12 → 编码器隐式上传（CPU→GPU） | 源码确认（[capture.py:1063-1069](</D:/dsh projects/droid-extend/host/capture.py#L1063-L1069>)） |
| gdigrab | CPU GDI 截图 → CPU fps/yuv420p → 编码器上传 | 源码确认 |
| 收音/解码端 | 手机端 MediaCodec 硬件解码输出到 Surface；无音频、无编码端“回读” | 源码确认 |

**结论**：native 的 GPU 路径在结构上已经避免整帧回读，这解释了历史日志中“原生比 ddagrab 启动快约 2.3 秒、内存带宽更低、尾延迟更稳”的方向；但这是 **C++ 原生 vs ffmpeg** 的历史对照，不是 Rust 的收益，也用来说明：**Rust 重写主机编排层不会自动改善采集/转换/编码这段**，除非把采集器本身重写并实测。

### 4.3 帧队列、背压、丢帧、时间戳与同步

- **主机侧**：`capture.py` 的 `MAX_QUEUE=6` 是唯一队列；reader 在 `_cv.wait` 上被背压，队列满时不读管道（[capture.py:873,1338-1359](</D:/dsh projects/droid-extend/host/capture.py#L873,1338-L1359>)）。`StreamServer.put()` 在 pump 线程里逐 AU 同步写 socket，**没有发送队列、没有丢帧策略**（[server.py:402-435](</D:/dsh projects/droid-extend/host/server.py#L402-L435>)）；慢手机会通过 `send_wait=0.25s`/`send_stall=2.0s` 反压到采集管道，最终可能丢编码前帧或触发恢复。
- **Android 侧**：`VideoDecoder.QUEUE_WAIT_MS=2`（源码注释明确 40ms 曾导致延迟 15→43ms）、`DEQ_TIMEOUT_US=1000`、`DEQ_OUTPUT_US=5000`、`MAX_IN_FLIGHT=0`（死分支）、`STALE_SKIP_US=120000`（120ms）；`feed` 在输入队列满时等 2ms 不丢帧；连续 3 次 `queueFullRun` 或音频/延迟落后 120ms 时 `skipToNextKey("...")`，`flush` 解码器并上行 `DXK1` 请求关键帧（[VideoDecoder.java:33-66,211-237,626-719](</D:/dsh projects/droid-extend/android/src/com/droidextend/VideoDecoder.java#L33-L66>)、[StreamClient.java:407-427](</D:/dsh projects/droid-extend/android/src/com/droidextend/StreamClient.java#L407-L427>)）。
- **两条矛盾的输出策略**：
  - `drainLoop`（当前 `configure→startDrain` 启动的线程）一次取空输出队列，**旧帧不渲染、只显示最新帧**（[VideoDecoder.java:756-838](</D:/dsh projects/droid-extend/android/src/com/droidextend/VideoDecoder.java#L756-L838>)）。
  - `drain()`（仅当 `drainThread==null` 时在 `queue()` 内兜底）把所有就绪帧都 `releaseOutputBuffer(last, true)`，注释明确“丢掉旧帧会让面板拿到的帧数减半”（[VideoDecoder.java:871-916](</D:/dsh projects/droid-extend/android/src/com/droidextend/VideoDecoder.java#L871-L916>)）。
  - 历史 1.9.3 曾因“只显示最后一帧”导致显示帧率 120→80 而回退；2.x 又在 `drainLoop` 重新引入旧帧不渲染。**两套策略并存、注释互相矛盾，实际哪条生效及是否丢显示帧需真机验证**（`[需实机验证]`）。
- **时间戳/同步**：
  - 主机 `clock.now_us()` 用 `time.monotonic()*1e6`，避免墙钟跳变；但**戳记在 reader 读到编码字节之后**，不是采集时刻；同 chunk 共用。
  - 手机握手获得 `clockSkewUs`；早期用负样本/最小延迟修正，之后按窗口漂移重同步；`latUs > 120ms` 跳关键帧（`[StreamClient.java:300-347,449-541](</D:/dsh projects/droid-extend/android/src/com/droidextend/StreamClient.java#L300-L347>)`）。
  - **PTS 是合成的**：`frameIndex * 1e6 / max(fps,1)`，不是主机戳（[VideoDecoder.java:697-703](</D:/dsh projects/droid-extend/android/src/com/droidextend/VideoDecoder.java#L697-L703>)）；无音频、无 A/V 同步；整体是 latest-wins 的屏幕镜像语义。
  - 延迟统计：`noteShown` 用 `nowUs - hostStampUs`，负值夹 0，超过 10s 或早于 -2ms 忽略；`latency_p50/p90` 取最近 256 帧环形窗口；`max` 取值即重置；`net_ms = max(recvUs - hostStamp,0)`，`dec_ms = nowUs - recvUs`；`iq_ms = handUs - recvUs`、`codec_ms = nowUs - handUs`（`[VideoDecoder.java:291-338,814-870,934-964](</D:/dsh projects/droid-extend/android/src/com/droidextend/VideoDecoder.java#L291-L338>)`）。
  - 主机日志 `发送 X Mbps` 用的是 `capture.stats["bytes"]` 差分（reader 读到的字节），不是 socket 已发送字节；`send_ms`/`server.stats.bytes` 未进入该行（[session.py:1444-1455,1519-1530](</D:/dsh projects/droid-extend/host/session.py#L1444-L1455>)、[server.py:134-135](</D:/dsh projects/droid-extend/host/server.py#L134-L135>)）。

### 4.4 释放与职责混杂

- `Capture.stop()` 会 kill 子进程并关闭管道，但**不 join reader/stderr 线程**（[capture.py:1368-1381](</D:/dsh projects/droid-extend/host/capture.py#L1368-L1381>)）；native 侧 teardown 顺序为逆序释放（[DroidCapture.cpp:1598-1623](</D:/dsh projects/droid-extend/tools/native/DroidCapture.cpp#L1598-L1623>)），控制线程 `std::thread(control_thread).detach()` 读取 stdin（[DroidCapture.cpp:1049](</D:/dsh projects/droid-extend/tools/native/DroidCapture.cpp#L1049>)）。
- `VideoDecoder.reset()` 不 join 就 `stop/release`，与 `drainLoop`/`showOne` 存在潜在竞态；`configure` 重试时未释放第一次打开的 codec；`reset` 不清 `latWinN`/`handed`/`droppedOutput`（[VideoDecoder.java:400-475](</D:/dsh projects/droid-extend/android/src/com/droidextend/VideoDecoder.java#L400-L475>)）。
- 职责混杂已在 §2.3 说明：采集器同时做 DDA、色彩、光标、编码、协议输出、统计；`capture.py` 同时做后端、参数、进程、Annex-B 切分、队列、打戳；`session.py` 兼生命周期、恢复、IDR；`server.py` 相对干净；Android `StreamClient`/`VideoDecoder` 兼传输/时钟/统计/解码/渲染。
- **视频发送的明确缺陷**：`StreamServer._write()` 在 `select` 可写后用阻塞 `conn.send(view)`；同一个 `conn` 的 timeout 被 uplink 线程设为 `HELLO_LATE=3s` 或 `UPLINK_POLL=0.5s`，且 uplink 线程可能并发执行 `settimeout`；大关键帧/慢 USB 下 `send` 可阻塞到超时、抛出 `OSError` 被当成断开，或者短时阻塞 pump 线程（[server.py:250-274,371-400](</D:/dsh projects/droid-extend/host/server.py#L250-L274>)）。**源码确认，触发概率与真实影响需慢链路/大 IDR 实测**。

### 4.5 哪些可由架构改善，哪些必须实测

| 类别 | 可由架构/代码改善 | 必须实测/不能靠重写假设 |
|---|---|---|
| 采集/编码 | 拆分职责、每 AU 时间戳（`t_acq/t_enc` 随包）、背压策略显式化、编码器失败降级、取消/超时；把 GPU 资源所有权放进 RAII 边界 | 实际 DDA/NVENC 的吞吐、编码耗时 p50/p90、GPU 占用、采集间隔抖动、重复帧/丢帧；native 内部 `perf` 目前被主机丢弃（只保留 stderr 最后 4000 字符，[capture.py:923-941](</D:/dsh projects/droid-extend/host/capture.py#L923-L941>)、[DroidCapture.cpp:1568-1595](</D:/dsh projects/droid-extend/tools/native/DroidCapture.cpp#L1568-L1595>)） |
| 传输/发送 | 移除共享 socket timeout，改为单写者 + 非阻塞/分片发送 + 独立超时；明确丢帧/断开边界；可观测的 send 队列与字节数 | 当前 USB/adb reverse 实际吞吐（13.7–597 Mbps 因线材/端口而异）、大关键帧突发、发送阻塞对 p99 的影响 |
| 解码/显示 | `drainLoop` 与 `drain` 策略统一；`reset` 安全 join/移交所有权；configure 失败清理；固定 PTS/显示语义 | SurfaceFlinger/vsync 的真正 present 时间、MediaCodec 流水线固定深度、120fps 下丢帧/显示帧率；`drainLoop` 是否真的丢显示帧 |
| 时间戳/测量 | 逐帧时间戳链（采集→编码→发送→接收→入队→输出→release→present）；主机日志输出真实 socket 字节；修正文档口径 | 真实终端到终端延迟（需要 FrameTimeline/SurfaceFlinger 或外部高速相机校准）；Rust vs Python 的差异是否超过噪声 |
| 性能 | 去掉 Python 编排开销（具体多少未测）、减少拷贝/线程/锁、降低内存/启动时间（收益待测） | **Rust 不会改变 MediaCodec 流水线、USB 物理带宽、NVENC 编码耗时、DWM/VDD 合成**；不能承诺“低延迟或高 FPS” |

**Rust ≠ 低延迟**：按现有代码，端到端延迟的主要组成是 DDA→NVENC 延迟、USB/adb reverse、手机 MediaCodec 流水线（历史 `codec_ms` 约等于一个帧间隔：120fps 10–12ms、90fps 17–18ms）以及合成/vsync；主机 Python 的编排、pump、send 可能贡献数毫秒并可造成尾延迟，但**尚未隔离测量**。另外，当前 `DroidCapture` 本身已是 C++，重写主机层不会改变它。

---

## 5. 模块评估矩阵

> 评级是定性判断；证据行号见各节。`收益` 说明收益类型；`风险` 包含兼容/交付/测试难度。

| 模块 | 当前实现（证据） | Rust 适配难度 | 重写收益 | 重写风险 | 推荐方案 | 验收方式 |
|---|---|---|---|---|---|---|
| **应用入口/生命周期** | 唯一入口 `host/webui/main.py`；启动做 CLR/WebView2/空格路径适配，`after_start` 轮询 HWND；`.dx-running` 自愈；退出 join 30s；`Core.start/stop` 无守卫；`on_closing` 异常不退出（§3.1、§6 H2） | 高 | 中高：内存安全、明确状态机、去 pythonnet/CLR/启动 hack、缩短异常退出风险 | 高：WebView2 初始化/退出、单实例/托盘/关机预算、与旧行为兼容 | **有条件重写**；阶段 7；保留 `--fix-display` 独立轻量 bin；先冻结关闭/自愈语义 | 启动/关闭/关机/崩溃恢复 E2E；无残留进程/端口/虚拟屏；冷启动 n≥10 |
| **配置系统** | `settings.py` 44 键白名单、无 schema 版本、坏文件静默回默认、`bool("false")` 为 True、`theme`/`auto_extra` 未落盘、旧迁移断链（§2.4、§6 H7/M1/M6） | 低 | 中：修复持久化/迁移/类型安全/可诊断；收益在维护性与兼容，不是性能 | 中：升级/降级兼容、旧目录迁移、用户设置不可丢 | **建议重写（优先）**；阶段 1；serde + 显式 schema 版本 + 备份 + 迁移 + 未知键策略 | 44+ 键往返/损坏/迁移/并发保存测试；旧 2.4.9 设置可读；重启后主题/自启参数保持 |
| **ADB/设备管理** | `adb.py` 561 行，封装 adb 子进程；`run` 超时 kill+第二次 `communicate()` 无超时；`_powershell` 超时不杀；`prepare_device` 清空全部 reverse；APK 版本/安装/更新确认（§3.2、§6 H7/H8/M3） | 中 | 中高：取消/超时/结构清晰、错误分类、设备/隧道可测；不改变 adb 本身 | 中：USB/驱动/华为/HDC 兼容、多设备选择、APK 签名 | **建议重写**；阶段 2；纯 Rust 封装 adb.exe + 可注入 Transport 做单测 | 真机连接/断开/重连；多设备/未授权/离线；APK 新旧版本/不兼容重装；reverse 不误删其他工具 |
| **通信协议** | 视频 DXS3 + DXH1/DXP1/DXU1/DXL1/DXK1；触摸 9 字节 `<BHHI>`；无版本/能力协商；`server.py`/`touch.py` 注释仍有旧协议；固定端口 27183/27184（[server.py:1-14,85-97](</D:/dsh projects/droid-extend/host/server.py#L1-L14>)、[touch.py:7-12,37](</D:/dsh projects/droid-extend/host/touch.py#L7-L12>)） | 中 | 高：协议逻辑可完全单测、错误/所有权清晰、时钟与背压集中；修复共享 socket 问题 | 中：Android 端兼容、握手/时钟/迟到 hello、旧 APK | **建议重写（优先固化）**；阶段 3；先写测试向量与兼容矩阵，再实现；触摸协议保持 9 字节兼容 | 旧 APK 与新主机互通；新协议/旧主机双测；握手/迟到 hello/uplink/断连/时钟漂移；大帧发送 |
| **虚拟显示器控制** | `win_display.py` 764 行（CCD/DEVMODE/拓扑）；`vdd.py` 1,330 行（PS/nefcon/PnP/模式 XML）；`repair.py` 硬编码 `ROOT\DISPLAY\0001`；自愈/关闭 fast 路径；第三方虚拟屏过滤不一致（§3.3、§6 H1/M7） | 极高 | 中：主要收益是归属正确、错误可诊断、状态可测；**性能/功能收益有限**，因为 Windows 显示 API 复杂度不变 | 极高：CCD flag、ABI 结构体、UAC、PnP 实例号、驱动模式表上限、Windows 拓扑记忆、第三方虚拟屏共存 | **有条件重写；先修归属/自愈，不在阶段 1-4 之外冒进**；阶段 4；Win32/CCD 直接封装 + 保留脚本/nefcon 作为可替换后端；禁止固定实例 id | 多虚拟适配器真机（≥2 第三方虚拟屏 + MttVDD 在不同序号）；UAC 取消/拒绝/无管理员；extend/mirror/retarget；关机 2 秒清理；`--fix-display`；模式表 ≤90 |
| **桌面采集** | `capture.py`（DroidCapture/ffmpeg 进程管理、Annex-B 切分、队列、打戳） + `DroidCapture.cpp`（DDA/D3D11 转换/光标/NVENC 1,624 行，无头文件/构建脚本） | 高 | 中高：编排层可去 Python/去拷贝/统一时间戳/背压；**若重写采集器本身，收益/风险都需实测** | 高：DDA 多显卡、光标、颜色、NVENC、GPU 资源生命周期、原生不可复现构建 | **先保留 native sidecar，只重写编排层（阶段 5 起步）；Rust DDA/NVENC 作为后续独立实验，不纳入首版承诺** | 采集 FPS/新内容占比/编码耗时/GPU；多显卡/多输出/无 VDD；光标/颜色回归；进程崩溃恢复 |
| **视频编码** | 主要用 NVENC（native 与 ffmpeg nvenc）；支持 HEVC/H.264、CBR/VBR/CQ、P1–P7、GOP/VBV；回退编码器不自动（`best_encoder` 死代码） | 高（若重写编码器） / 低（若保留） | **低**：重写编码器无意义；Rust 封装收益主要是错误/参数/生命周期 | 高：画质/延迟/驱动兼容 | **保留现有**：FFmpeg/NVENC + `DroidCapture` 的编码路径；Rust 只负责参数与进程编排、可观测指标 | 同配置编码吞吐/画质/延迟对照；编码器失败降级；参数生效值归档 |
| **触摸反控** | Android `InputQueue` 9B 协议、16ms 节流、MOVE 合并；主机 `TouchServer`/`Injector`；完整手势状态机；`core.py` 运行中开关不生效、NOTICE 类型不匹配、多连接无锁、托盘不释放（§3.4、§6 H5/M4） | 中 | 中高：可测试状态机、明确连接所有权、修复运行时开关/通知/多连接；直接改善可靠性与可测性 | 中：坐标/DPI/多显示器/缩放、Win32 `SendInput` 权限、Android 手势兼容 | **建议重写**；阶段 6；先保持 9 字节协议不变，单活跃连接；修复 `set_touch`/NOTICE/托盘释放；坐标/滚动单位统一需双端协议决策 | 回环 socket 单测 + 真机点/拖/双击/右键/滚轮/多指；DPI/多屏/裁切/cover；断连/重连/旧连接；运行中开关；托盘 |
| **GUI/桥接** | pywebview + `Bridge` 13 个公开方法/28 个 act；Win32 无边框窗口 + GDI 标题栏 + region 挖洞；前端 896 行 JS；关闭/DPI/更新安装/条款存在多个边界问题（§2.1、§6 M9） | 高 | 中高：去 CLR/pythonnet/Tk/标题栏 hack、统一错误与事件、缩小桥接暴露面；**前端资产可直接复用** | 高：不是“顺手替换”；标题栏命中/DPI/主题/关闭/托盘/WebView2 生命周期风险高 | **最后迁移**；先做运行时确认与标题栏方案决策（保留 hybrid vs 全 HTML/原生）；优先 `webview2-com`（保留自有 HWND）；HTML/CSS/JS 原样保留 | 8 页设置、模态框、日志、更新、条款、托盘、单实例、关闭/关机、DPI 跨屏、标题栏拖动/双击/右键/边缘吸附 |
| **Android 客户端** | Java 5,253 行；单 Activity，无 Service/前台服务/开机接收器；HUD 是 Activity 内 View；后台依赖 Activity + WakeLock；目标 34；`AppLog` 非线程安全；InputQueue 溢出边界问题（§3、§6 M4/M8） | 中（若重写） | **低-中**：保留即可；收益主要在后台保活/协议演进/输入边界，不是语言替换 | 中：设备兼容、省电策略、MediaCodec/厂商差异 | **保留现有 Java，不重写**；阶段 8 只做与迁移强相关的改动（协议兼容/必要的前台服务或滚动归一化，均需单独立项） | 旧/新 APK 与主机互通；后台/锁屏/切前台；多机型手测 |
| **安装/更新/卸载** | Inno Setup；GitHub Releases；SHA-256/白名单/大小/MZ；无签名；脚本 fire-and-forget；卸载删除数据含 token、不清自启、迁移断链；`uninstall-cleanup.txt` 死机制（§3.5、§6 H3/H7/M11） | 中 | 高：单一版本真源、签名/回执/可取消/可回滚、清理与迁移修复、发布可复现；安全收益明确 | 中高：UAC/关闭应用/升级/卸载的真实机测试、旧版升级兼容、GitHub 发布资产名兼容 | **建议重写**；阶段 9；`xtask` 取代 Python 发布/构建工具；保留 Inno Setup 与安装器 AppId/资产命名；内嵌验签与安装结果回执 | 干净 VM 安装/升级/卸载；旧 2.4.9 → 新版本；UAC 取消/拒绝；断网/篡改安装包；开机任务/数据/token/驱动保留；卸载后无残留 |
| **打包/构建/发布** | `release.py`、`android/build.py`、`provision2.py`；工具链/keystore/版本多处手写；CI 不构建 exe/安装包；原生无构建脚本（§2.4） | 中 | 高：可复现、可审计、减少发布事故；Rust `xtask` 是自然落点 | 中：Inno/Android/PyInstaller 工具链固定与校验；迁移期旧入口兼容 | **建议重写（xtask）**；阶段 9；固定工具版本+SHA、锁定依赖、CI 构建；保留 PS/bat 驱动脚本与 Inno | 干净 runner 一条命令产出 APK/exe/安装包；产物版本/HEAD/哈希一致；`release --dry-run` 无副作用；重复发布幂等 |

---

## 6. 已发现问题（仅列证据充分项）

> 说明：`H` 为高，`M` 为中，`L` 为低。没有发现已被源码确证的远端无交互 RCE，因此 Critical 为 0；H6 是本机权限边界问题，单独说明。每条均标注证据等级。

### Critical

未发现符合“可确证、远程可利用或必然造成数据损坏/不可恢复”的 Critical 项。
但 **H6（管理员进程的本地无认证输入端口）** 与 **H3（更新无签名）** 组合时具有较高安全意义，详见 H 级。

### High

**H1. 虚拟屏 fast 清理硬编码 `ROOT\DISPLAY\0001`，可能禁错第三方虚拟设备、漏禁 MttVDD** `[源码确认]`
- 证据：[repair.py:26-31](</D:/dsh projects/droid-extend/host/webui/repair.py#L26-L31>) 定义 `NODE_ID="ROOT\\DISPLAY\\0001"`，注释误以为实例 id 由 INF 固定；[repair.py:86-93](</D:/dsh projects/droid-extend/host/webui/repair.py#L86-L93>) 在 `fast` 路径或发现自家适配器时直接 `set_enabled_fast(False, ids=(NODE_ID,))`；[vdd.py:1267-1318](</D:/dsh projects/droid-extend/host/vdd.py#L1267-L1318>) 传 `ids` 时跳过 `device_node_exists`、直接 `pnputil /disable-device`，不校验归属；而 [MttVDD.inf:19-20](</D:/dsh projects/droid-extend/tools/vdd/vdd25/VirtualDisplayDriver/MttVDD.inf#L19-L20>) 只声明 `Root\MttVDD`，没有固定序号；[vdd_uninstall.ps1:41-50](</D:/dsh projects/droid-extend/tools/vdd_uninstall.ps1#L41-L50>) 明确实例 id 是 `ROOT\DISPLAY\` + 序号。仓库历史日志还记录了 MuMu=0000、Parsec=0001、ours=0002 的机器（见 audit-display 报告引用的 CHANGELOG 与 `vdd_install.log`；`[需真机复现]`）。
- 影响：关机 fast 清理、`--fix-display`、启动自愈可能禁用 Parsec/MuMu 等第三方节点，同时留下 MttVDD 未禁用；若 0001 不存在则 pnputil 失败回退慢路径才“碰巧正确”。
- 相关但不确认：`win_display.is_our_display` 仅匹配适配器 `id+desc`，不检查 monitor id，与 `vdd.find_vdd_adapter` 的三段判据不一致（[win_display.py:589-597](</D:/dsh projects/droid-extend/host/win_display.py#L589-L597>)）；是否实际误判取决于 `EnumDisplayDevicesW` 返回的 `DeviceID`，`[需实机验证]`。

**H2. 启停/退出/自愈并发与清理缺口** `[源码确认/推断]`
- `Core.start`/`stop` 没有 busy/状态守卫，可直接并发调用（[core.py:1316-1363](</D:/dsh projects/droid-extend/host/webui/core.py#L1316-L1363>)）；`Session.start_stream` 不 join 旧 server/pump，却 `_stop.clear()`，旧 pump 可能被“复活”（[session.py:934-962](</D:/dsh projects/droid-extend/host/session.py#L934-L962>)）；`StreamServer.start` 使用 `SO_REUSEADDR`，重复启动可重复绑定 27183（[server.py:147-155](</D:/dsh projects/droid-extend/host/server.py#L147-L155>)）。
- `Core.__init__` 已 `_lastrun_done.set()`（[core.py:115-116](</D:/dsh projects/droid-extend/host/webui/core.py#L115-L116>)），`_start_work` 的 `wait(20)` 实际等不到自愈；`_check_last_run` 可与其并发清理/挂屏（[core.py:1178-1229](</D:/dsh projects/droid-extend/host/webui/core.py#L1178-L1229>)、[core.py:1324-1344](</D:/dsh projects/droid-extend/host/webui/core.py#L1324-L1344>)）。
- `_start_work` 在 `apply_display` 成功后若 `prepare_device`/`start_stream` 失败，仅回 `ready`，不 detach、不清 `_display_applied`（[core.py:1324-1344](</D:/dsh projects/droid-extend/host/webui/core.py#L1324-L1344>)）。
- `_recover_capture` 未持 `_capture_lock`（[session.py:1281-1338](</D:/dsh projects/droid-extend/host/session.py#L1281-L1338>) vs [session.py:1110-1158](</D:/dsh projects/droid-extend/host/session.py#L1110-L1158>)）；fatal 后 `_pump_loop`/`_ensure_capture` 不检查 fatal，6 秒后仍可能重启采集（[session.py:1211-1246](</D:/dsh projects/droid-extend/host/session.py#L1211-L1246>)）。
- 退出 `view.destroy` 只 `join(30)`，清理超时被截断（[main.py:679-684](</D:/dsh projects/droid-extend/host/webui/main.py#L679-L684>)）；`on_closing` 无去重，`_closing_work` 异常分支只把 `r="quit"` 却不调用 `quit_app()`（[bridge.py:337-365](</D:/dsh projects/droid-extend/host/webui/bridge.py#L337-L365>)）。
- 更新前 `skip_vdd_off=True`（[core.py:835](</D:/dsh projects/droid-extend/host/webui/core.py#L835>)）意图跳过 VDD 关闭，但 `Core.shutdown` 的 belt 在 `deep` 且曾投屏/仍 live 时仍强制 `vd.set_enabled(False)`（[core.py:1276-1284](</D:/dsh projects/droid-extend/host/webui/core.py#L1276-L1284>)）。

**H3. 自更新完整性/可观测性不足：无签名、结果不可回传、失败静默重启** `[源码确认]`
- 下载只校验 SHA-256（来源为同一 GitHub API 的 `asset.digest` 或 release 正文首行，二者是 `or` 回退，不是“两处必须一致”（[update.py:110-125,213,299-305](</D:/dsh projects/droid-extend/host/update.py#L110-L125>)）；`signature_status` 仅信息性，未进入安装路径（[update.py:338-355](</D:/dsh projects/droid-extend/host/update.py#L338-L355>)）；`DroidExtend.exe` 与 `Setup-2.4.9.exe` 实测均为 `NotSigned`。
- `run_installer` 只保证后台 PowerShell 启动（[update.py:464-498](</D:/dsh projects/droid-extend/host/update.py#L464-L498>)）；脚本等原 PID 最多 180 秒，超时仍继续安装（[update.py:377-400](</D:/dsh projects/droid-extend/host/update.py#L377-L400>)）；Inno 退出码只写日志；失败也照常重启/删安装包；`core` 无取消（未传 `cancel`，[core.py:817](</D:/dsh projects/droid-extend/host/webui/core.py#L817>)）、无失败提示、无回滚。
- 更新脚本写入用户可配置的 `update_dir`，以 `-ExecutionPolicy Bypass` 启动（[update.py:444-497](</D:/dsh projects/droid-extend/host/update.py#L444-L497>)），进一步放大无签名风险。
- README 却宣称 digest 与正文校验表“两处必须对得上”（[README.md:603-604](</D:/dsh projects/droid-extend/README.md#L603-L604>)），与实现不符。

**H4. 视频发送在共享阻塞 socket 上并发修改 timeout，慢链路/大帧可阻塞或误断** `[源码确认，触发需实测]`
- `_write` 在 `select` 后用 `conn.send(view)`；`_read_uplink` 把同一个 `conn` 的 timeout 设为 `HELLO_LATE(3s)` 或 `UPLINK_POLL(0.5s)`，退出时才设回 `None`（[server.py:237-276,371-400](</D:/dsh projects/droid-extend/host/server.py#L237-L276>)）。Python socket timeout 是共享属性，`send` 可能因 0.5/3s 超时抛 `OSError` 被当作断线；也可能在 `send` 上阻塞 pump 线程直到超时，同时 `send_stall=2.0s` 无法在阻塞期间生效。
- `put()` 无发送队列、无丢帧，慢手机反压至采集管道（[server.py:402-435](</D:/dsh projects/droid-extend/host/server.py#L402-L435>)）。这与“低延迟/稳定”直接相关，应作为 Rust 会话服务器重写的重点验收项。

**H5. 触摸反控：运行中开关失效、停止不彻底、多连接竞态、托盘不释放、NOTICE 不显示** `[源码确认]`
- WebUI 运行中改“手机触摸控制电脑鼠标”：`_set_field` 仅保存设置（[core.py:378-394](</D:/dsh projects/droid-extend/host/webui/core.py#L378-L394>)），`bridge.act("set")` 不调用 `session.set_touch`（[bridge.py:83-87](</D:/dsh projects/droid-extend/host/webui/bridge.py#L83-L87>)）；只有 start/`apply_to_cfg` 或未使用的 `save_settings` 才把 `cfg.touch` 带进去。取消勾选后 `TouchServer` 仍在接收并注入，UI 状态与实际相反。
- `TouchServer.stop()` 只置停止事件，不关闭已 accept 的连接、不 join 线程（[touch.py:603-612](</D:/dsh projects/droid-extend/host/touch.py#L603-L612>)）；`listen(2)` + 每连接独立读线程，共享无锁的 `Injector`/`_last_click/_press/_snap`（[touch.py:401-409,431-464](</D:/dsh projects/droid-extend/host/touch.py#L401-L409>)）；旧连接 EOF 的 `finally: release("手机断开")` 可能抬起新连接正按住的键（[touch.py:486-495](</D:/dsh projects/droid-extend/host/touch.py#L486-L495>)）。
- 托盘隐藏走 `win.hide()`，不调用 `session.release_input`（[bridge.py:319-335](</D:/dsh projects/droid-extend/host/webui/bridge.py#L319-L335>)）；WebUI 路径没有任何 `release_input` 调用，只能等 30 秒看门狗或断连（[touch.py:446-450](</D:/dsh projects/droid-extend/host/touch.py#L446-L450>)）。
- 手机 NOTICE 通过 `_phone_notice(code,msg)` 原样转发 int `1/2/3`（[session.py:1000-1012](</D:/dsh projects/droid-extend/host/session.py#L1000-L1012>)），WebUI 却比较字符串 `"off"/"gone"/"error"`（[core.py:151-155](</D:/dsh projects/droid-extend/host/webui/core.py#L151-L155>)），永不匹配；且 `_refresh_status` 每 0.5 秒在连接时清空 `note`（[core.py:448-465](</D:/dsh projects/droid-extend/host/webui/core.py#L448-L465>)），即使匹配也最多存活半秒。

**H6. 管理员进程的本地攻击面：27184 无认证 + 桥接/页面权限过宽** `[源码确认；风险利用需本地条件]`
- `TouchServer` 绑定 `127.0.0.1:27184`，无握手/认证/来源校验（[touch.py:431-444](</D:/dsh projects/droid-extend/host/touch.py#L431-L444>)）；主机进程以管理员权限运行（`release.py:304-309` 的 `--uac-admin`，安装器 `PrivilegesRequired=admin`）。本机非提权进程可连接 27184，使提权后的 DroidExtend 调用 `SendInput` 注入鼠标事件；在 Windows UIPI 下这可能跨越完整性边界（对提权窗口/对话框点击），虽 UAC 安全桌面受保护，仍值得按 H 级处理。`[源码确认；实际 UIPI 效果与可利用性需安全评审/实测]`
- `Bridge.act("open_url")` 对任意 URL 直接 `webbrowser.open`，`open_dir` 对任意路径 `os.startfile`；`evaluate_js` 虽只用静态字符串，但页面是本地 `file://`、无 CSP、且运行在管理员进程（[bridge.py:101-109](</D:/dsh projects/droid-extend/host/webui/bridge.py#L101-L109>)、[index.html:3-8](</D:/dsh projects/droid-extend/host/webui/web/index.html#L3-L8>)）。当前页面无远程脚本/无 DOM 注入点，风险受限，但应作为 Rust 桥接的加固项（URL 白名单、CSP、最小暴露面、拆提权 helper）。

**H7. 升级迁移断链、卸载数据/自启清理问题** `[源码确认；真实卸载未执行]`
- `settings.migrate_legacy`、`paths.migrate_old_data_dir`、`paths.clean_old_temp` 只在废弃的 `host/app.py:4810-4814` 被调用（全仓 grep 证实）；新入口 `host/webui/main.py` 从不调用。从旧布局（≤1.6.5 的 `~/.droidextend` / `%LOCALAPPDATA%\DroidExtend\data_dir.txt`）升级的用户会丢设置/日志，旧 TEMP 脚本不清理。
- 安装器 `[UninstallDelete]` 删除 `{app}\*`、`updates`、`tools`、`logs`、`_runtime`、`diagnostics`、`cursor-profile.json` 以及 `%LOCALAPPDATA%\DroidExtend`（[DroidExtend.iss:214-246](</D:/dsh projects/droid-extend/tools/installer/DroidExtend.iss#L214-L246>)），后者包含 `release.py:70-73` 的第三 token 路径 `github.token`；确认框只承诺保留驱动，未提示会清掉设置/日志/更新缓存/token。自定义 `update_dir` 又不会被清理。
- 自启动用计划任务 `DroidExtend`（失败回退 HKCU Run）（[autostart.py:80-113,134-151](</D:/dsh projects/droid-extend/host/autostart.py#L80-L113>)），安装器无对应删除命令，卸载后会留下指向已删 exe 的任务/注册表项；`uninstall-cleanup.txt` 在 `.iss` 被读取但全仓无写入方，属死代码（[DroidExtend.iss:250-257](</D:/dsh projects/droid-extend/tools/installer/DroidExtend.iss#L250-L257>)）。

**H8. 断链恢复与无人值守启动链缺口** `[源码确认/推断]`
- `_keep_link` 只在 `server.conn is None` 时运行（[session.py:1386](</D:/dsh projects/droid-extend/host/session.py#L1386>)）；`_read_uplink` 收到 EOF 只 return，不清 `conn`（[server.py:262-265,237-276](</D:/dsh projects/droid-extend/host/server.py#L262-L265>)）；`put()` 写失败才清。若此时 `capture is None`，`_pump_loop` 走 `continue` 不调 `_tick`，`_keep_link` 不执行（[session.py:1218-1228](</D:/dsh projects/droid-extend/host/session.py#L1218-L1228>)），重连要等 capture 启动或手机重新连接。
- `_ask_install` 的 docstring 与页面注释都说“无人应答超时按 yes”，但 `_ask()` 初始 `answer=None`，超时返回 None，经 `bool()` 变成 **False（不更新）**（[core.py:160-185](</D:/dsh projects/droid-extend/host/webui/core.py#L160-L185>)）；自动/无人值守启动时旧 APK 不更新且最多阻塞 300 秒；模态框超时后也滞留（[app.js:776-806](</D:/dsh projects/droid-extend/host/webui/web/app.js#L776-L806>)）。

### Medium

- **M1 主题/自启参数不落盘与默认冲突** `[源码确认]`：settings 白名单无 `theme`、`auto_extra`（[settings.py:48-115](</D:/dsh projects/droid-extend/host/settings.py#L48-L115>)）；`core.form` 读 theme（默认 auto），`bridge.theme_frame` 把 `theme!="light"` 当深色（[bridge.py:64-76](</D:/dsh projects/droid-extend/host/webui/bridge.py#L64-L76>)），重启后主题回 auto/首帧深色；`_sync_autostart` 读写的 `auto_extra` 每次启动都不存在，会反复重写自启项（[core.py:1068-1093](</D:/dsh projects/droid-extend/host/webui/core.py#L1068-L1093>)）。
- **M2 主界面自定义宽高首次启动不生效 + 事件重复绑定/双重渲染** `[源码确认]`：`#inpW/#inpH` 依赖 `bindInputs()`，但只有 `renderPage()` 调它，而 `pywebviewready` 未调用（[app.js:592-641](</D:/dsh projects/droid-extend/host/webui/web/app.js#L592-L641>)、[index.html:61-63](</D:/dsh projects/droid-extend/host/webui/web/index.html#L61-L63>)）；`bindSelects` 无去重；导航点击先 `renderNav()` 又直接 `renderPage()`（[app.js:213-225,266-267](</D:/dsh projects/droid-extend/host/webui/web/app.js#L213-L225>)）。
- **M3 触摸语义/队列边界** `[源码确认；手势体验需真机]`：滚动 `twoX` 乘 aspect、`twoY` 不乘，主机按 40 单位=1 格（与 `WHEEL_DELTA=120` 注释不一致，[MainActivity.java:976-989,1052-1071](</D:/dsh projects/droid-extend/android/src/com/droidextend/MainActivity.java#L976-L989>)、[touch.py:259-278,355-381](</D:/dsh projects/droid-extend/host/touch.py#L259-L278>)）；双指轻点阈值量纲混用、RCLICK 取 pointer 0；`InputQueue.add` 无条件更新 `lastX/lastY`，SCROLL/NOTICE 的 x/y=0 会污染最后触摸点；溢出清空 events 时不清 pending MOVE，`drain` 可能把旧 MOVE 拼到新 UP/DOWN 后（[InputQueue.java:77-99,150-180](</D:/dsh projects/droid-extend/android/src/com/droidextend/InputQueue.java#L77-L99>)）；`InputQueueTest` 未覆盖这些边界（[InputQueueTest.java:51-76](</D:/dsh projects/droid-extend/android/test/InputQueueTest.java#L51-L76>)）；断连/触摸关闭期间积压旧输入无 TTL，恢复后照常注入；`flush` 只等队列空，不是发送屏障，`APP_GONE` 可能丢失（[InputClient.java:123-173,234-245](</D:/dsh projects/droid-extend/android/src/com/droidextend/InputClient.java#L123-L173>)）。
- **M4 预发布排序与测试渠道语义** `[源码确认]`：`ver_key` 忽略 beta 计数，`newer` 对同数字任意不同预发布后缀双向为 True；`check_prerelease` 的列表包含正式版、只取 20 条、依赖 GitHub 排序（[update.py:83-107,146-158](</D:/dsh projects/droid-extend/host/update.py#L83-L107>)）；`test_update.py` 只断言单向（[test_update.py:56-59](</D:/dsh projects/droid-extend/tests/test_update.py#L56-L59>)）；`release.py --prerelease` 只设 GitHub 标记，不改版本号/文件名。
- **M5 配置健壮性与校验** `[源码确认]`：`bool("false")` 变 True、坏文件静默回默认并被下次保存覆盖、白名单丢未知键、无 schema/备份（[settings.py:151-217](</D:/dsh projects/droid-extend/host/settings.py#L151-L217>)）；`session.DEFAULTS` 的 `spatial_aq/gop/monitor/auto_launch` 永不落盘（[session.py:28-57](</D:/dsh projects/droid-extend/host/session.py#L28-L57>)）；`_set_field` 对 hz/fps/bitrate/quality/坐标直接 `int()` 无范围校验，保存失败仍返回 True（[core.py:335-401](</D:/dsh projects/droid-extend/host/webui/core.py#L335-L401>)）；`reset_settings` 不重同步自启/语言/主题/cfg（[core.py:1302-1314](</D:/dsh projects/droid-extend/host/webui/core.py#L1302-L1314>)）。
- **M6 显示/驱动恢复与校验** `[源码确认；部分需真机]`：`detach` 失败后 `_display_applied` 已清空、不重试（[session.py:1629-1645](</D:/dsh projects/droid-extend/host/session.py#L1629-L1645>)）；`_set_mode_retry`/`retarget` 只校验宽高不校验刷新率/坐标（[session.py:607-609,779](</D:/dsh projects/droid-extend/host/session.py#L607-L609>)）；`_fit_size` reload 失败仍用旧名回退；`cleanup_orphans` 覆盖面有限且 `is_our_display` 与 `find_vdd_adapter` 判据不一致；`vdd_install.ps1` 用 `*Virtual Display*` 判成功，外部虚拟屏存在时可能假阳性；`vdd.py` 在 `done` 且 `code in _NO_SCRIPT` 时把 `node`（已禁用节点）也判成功（[vdd.py:374-380,561,675](</D:/dsh projects/droid-extend/host/vdd.py#L374-L380>)）。
- **M7 GUI/桥接边界问题** `[源码确认；标题栏命中需运行时验证]`：
  - 关闭异常分支不退出（[bridge.py:353-365](</D:/dsh projects/droid-extend/host/webui/bridge.py#L353-L365>)）；`askClose` 无单例可叠加；`_closing_work` 的 `evaluate_js` 异常被吞。
  - 重置设置确认框在 `_view` 为空或异常时按同意处理，取消仍返回 True（[bridge.py:151-171](</D:/dsh projects/droid-extend/host/webui/bridge.py#L151-L171>)）。
  - `theme:"auto"` 下页面跟随系统浅色，但 GDI 标题栏/DWM 固定深色（[bridge.py:64-76](</D:/dsh projects/droid-extend/host/webui/bridge.py#L64-L76>)、[main.py:607](</D:/dsh projects/droid-extend/host/webui/main.py#L607>)）；不处理 `WM_DPICHANGED`，跨 DPI 屏可能错位。
  - 标题栏命中代码漂移：`_native_band` 只初始化 False 无处置 True，`_cap_wndproc` 对浏览器进程子窗口可能装不上（[window.py:366,505-507,673-748](</D:/dsh projects/droid-extend/host/webui/window.py#L366>)）；`[需实机验证]` 当前拖动究竟靠哪条路径。
  - 更新安装失败进入死路：按钮被禁用且无重试/错误提示（[app.js:811-896](</D:/dsh projects/droid-extend/host/webui/web/app.js#L811-L896>)）；`core.install_update` 在无 `setup.url` 时打开浏览器却返回 False。
  - 条款 fail-open：`terms_pending` 异常返回 False，`acceptTerms` 结果被忽略；`privacy.py` 顶层拉入 Tk（[privacy.py:12-18](</D:/dsh projects/droid-extend/host/privacy.py#L12-L18>)、[core.py:986-1005](</D:/dsh projects/droid-extend/host/webui/core.py#L986-L1005>)、[app.js:658-663](</D:/dsh projects/droid-extend/host/webui/web/app.js#L658-L663>)）。
  - 日志轮询重叠/`log_since` 800 条上限会静默丢行、`clearLog` 只清 DOM、`saveLog` 无反馈（[app.js:107-117,623-632](</D:/dsh projects/droid-extend/host/webui/web/app.js#L107-L117>)、[core.py:124-138,853-866](</D:/dsh projects/droid-extend/host/webui/core.py#L124-L138>)）。
  - 几何只校验宽高不校验在屏，关机不保存几何；单实例激活只按标题/尺寸不校验 PID；`activate_existing` 可能误激活同名窗口（[main.py:485-503](</D:/dsh projects/droid-extend/host/webui/main.py#L485-L503>)、[window.py:310-340](</D:/dsh projects/droid-extend/host/webui/window.py#L310-L340>)）。
- **M8 Android 后台保活与输入侧稳定性** `[源码确认；厂商行为需真机]`：无 Service/前台服务/通知/开机接收器；`onPause` 仅在 finishing 时停，退后台依赖 Activity 进程 + `SCREEN_DIM_WAKE_LOCK`（已弃用），targetSdk 34 下可被系统/厂商回收；`KeepAlive` 仅跳系统页，文案“后台不会被系统杀掉”过强；`AppLog` 用静态非线程安全 `SimpleDateFormat`（[AndroidManifest.xml:9-13,39-50](</D:/dsh projects/droid-extend/android/AndroidManifest.xml#L9-L13>)、[MainActivity.java:253-257,1452-1458](</D:/dsh projects/droid-extend/android/src/com/droidextend/MainActivity.java#L253-L257>)、[KeepAlive.java:28-92,114-121](</D:/dsh projects/droid-extend/android/src/com/droidextend/KeepAlive.java#L28-L92>)、[AppLog.java:32-33,104-112](</D:/dsh projects/droid-extend/android/src/com/droidextend/AppLog.java#L32-L33>)）。
- **M9 安卓构建/发布可复现性** `[源码确认]`：`tools/sdk` 被忽略且无校验和；`sdk_manifest.json` 记 ext12，`provision2.py` 回退与 CI 用 ext7，三处漂移；keystore 缺失自动随机生成且密码硬编码（[build.py:49-51,237-243](</D:/dsh projects/droid-extend/android/build.py#L49-L51>)）；CI 不构建签名 APK；`release.py` 的 Inno 路径硬编码、无依赖锁定、`--dry-run` 需 token、`git add -A`、同名资产跳过、notes 校验缺失（[release.py:252-353,358-498](</D:/dsh projects/droid-extend/tools/release.py#L252-L353>)）；`.spec` 为过期生成物且硬编码开发机路径（[DroidExtend.spec:4,12,13,43](</D:/dsh projects/droid-extend/tools/pybuild/DroidExtend.spec#L4-L43>)）；CI 路径扫描漏 `.iss/.spec/.bat/.md/tools/tmp`（[ci.yml:43-67](</D:/dsh projects/droid-extend/.github/workflows/ci.yml#L43-L67>)）；`git add -A` 可能带入根 `updates/` 或未忽略产物（当前 `updates/` 为空，`DroidExtend-光标诊断.zip` 已跟踪）。
- **M10 文档/版本门禁** `[源码确认]`：2.4.3–2.4.9 changelog 缺章节；README 2.4.6/41MB、旧延迟字段、错误口径；`APP_DATE` 每次发版取今天；`versionCode` 递增、notes 双语、CHANGELOG 完整性均不校验；`doc_tidy_test.py` 未进 CI，且其按行匹配标题会被代码块内 `#` 干扰。
- **M11 协议/注释漂移** `[源码确认]`：`server.py:1-14` 仍写 DXS1/无 ts+note；`session.py:1230`、`StreamClient.java:325` 引用不存在的 `_hello_watch`；`touch.py:7-12` 写 7 字节旧格式；`MainActivity` 注释仍称 `sensorLandscape`；`StreamClient` 说“Nothing is skipped here any more”但紧接着 120ms 跳关键帧。此类漂移会误导迁移实现，阶段 0 应统一清理。
- **M12 后台句柄/进程清理不完整** `[源码确认]`：`vdd` 在超时后不杀子进程、提权脚本固定文件名复用（`droidextend_vdd_elevate.ps1`）、临时 `tmp/droidextend_vdd_<tag>.ps1` 不删（[vdd.py:233-269,321-326,485-487,1015,1043-1048](</D:/dsh projects/droid-extend/host/vdd.py#L233-L269>)）；`adb.run` 超时 kill 后再次 `communicate()` 无超时；`_powershell` 超时不杀（[adb.py:52-64,266-276](</D:/dsh projects/droid-extend/host/adb.py#L52-L64>)）；`adb reverse_remove_all` 会清他工具隧道；`vdd` 不校验 `reload_modes` 的非 0/4 退出码。
- **M13 更新安装的死操作与状态不一致** `[源码确认]`：`core._install_update_work` 硬编码 `delete_installer=True`，忽略 `settings.delete_installer`（[core.py:829](</D:/dsh projects/droid-extend/host/webui/core.py#L829>)）；`app.js` 点击“下载并安装”后立即禁用按钮，`core.install_update` 同步返回 False（如忙/无 setup.url）时页面无提示；`_install_update_work` 无取消；`run_installer` 的 `APPLY_PS1` 超时语义是“继续”，无任何失败回滚。
- **M14 首次启动/安装环境** `[源码确认]`：WebView2 检测“完全无注册表键算已装”，可能放行后由 pywebview 报错退出；`activate_existing` 不校验 PID；`sleep(1.2)` + 轮询 HWND 失败会导致 `_win=None`，桥接的 `win/drag` 失效且关闭 hook 延后注册（[main.py:342-389,587-660](</D:/dsh projects/droid-extend/host/webui/main.py#L342-L389>)）。
- **M15 触摸端口与协议演进** `[源码确认]`：27184 无认证、无线程间隔离（H6）；9 字节触摸格式自 1.6.0 起硬切且无版本协商；滚动单位/归一化若统一需要 Android 配套更新，应设计兼容期/双栈，不可单边修改（[touch.py:37](</D:/dsh projects/droid-extend/host/touch.py#L37>)、[InputClient.java:211-226](</D:/dsh projects/droid-extend/android/src/com/droidextend/InputClient.java#L211-L226>)）。

### Low

- `--fix-display` 按窗口标题查找、不校验 PID，托盘隐藏实例仍会被判为“正在运行”（[repair.py:132-140](</D:/dsh projects/droid-extend/host/webui/repair.py#L132-L140>)）；`_fix-display` 对同名其他窗口可能误判。
- `core.py:223` 调用的 `vd.live_name()` 在 `vdd.py` 不存在（死条件）；`session.py:1340-1359` mirror 模式找不到物理屏时报“虚拟显示器已从桌面消失”文案误导；`_set_mode_retry` 遇 `-2` 立即返回后 `apply_display` 只记日志仍继续。
- 死代码/未接线：`host/app.py` 整套 Tk；`vdd.set_count`/`set_count_and_restart`/`declared_count`/`install_cmd`/`uninstall_cmd`；`autostart.task_command`；`window.py` 自写拖动循环；`MainActivity.toVideo`；`InputQueue.clear`；`_abs`；`best_encoder`；`#edges` 样式；`_codeempty.iss`/`_nocode.iss`；`uninstall-cleanup.txt`。
- `settings.py` 注释 `vdd_off_mode` 写 `"desktop"` 而实际用 `"desk"`；`update_dir` 注释 `""=%TEMP%` 实际为 `data_dir()/updates`；`touch.py` 引用的 `server.StreamServer._hello_watch` 不存在；`app.js` 的 `#ver` 静态占位 `v2.4.2`；`win()` 未知动作返回 True 而 `act()` 未知返回 False。
- `window.py` 旧拖动循环、`_native_band` 等死分支增加迁移误读风险；必要时做“运行时验证后再删”。
- `README.en.md` 与 `README.md` 中英更新不同步（例如 2.4.6/41MB 两处都有）；`AGENTS.md` 要求新文档必须中英双语，但 2.4.3+ 真实变更缺少 changelog，release notes 只在被忽略的 `dist/`。

---

## 7. 目标架构图与 crate 规划（基于 §2 设计的审计修订）

> 遵循你已确认的方向：**不保留 Python（最终）**、优先 Windows 端、HTML/CSS/JS 保留、C++ `DroidCapture` 先保留 sidecar、阶段 9 用 Rust `xtask` 取代 `release.py`/`android/build.py`/`provision2.py`、PS/bat 驱动脚本保留。与已交付 §2 设计一致：**无 Tokio，OS 线程 + crossbeam/parking_lot；10 个 crate + xtask；Win32 自有窗口 + WebView2；WinHTTP；阶段 0–10、版本从 3.0.0-beta.1 开始**。
> **审计修订**：§2 原建议 GNU 工具链；本机实测无 rustc/cargo/rustup、无 g++/gcc，但已有 MSVC 2022（`D:\msvc2022`）。阶段 1 前需决定采用 **MSVC（本机已具备，推荐默认）** 还是安装 GNU 工具链；同时本机 WebView2 158 与 Inno Setup 6 已安装。工具链选择需用户确认并写入 ADR。

### 7.1 架构图（Mermaid）

```mermaid
flowchart LR
  subgraph UI["前端（原样保留 HTML/CSS/JS）"]
    WEB["web/index.html + app.js + style.css"]
  end
  subgraph HOST["Rust 主机端（DroidExtend.exe，管理员）"]
    SHELL["dx-shell<br/>Win32 窗口 / WebView2 / GDI 或原生标题栏<br/>桥接 shim / 托盘 / 单实例 / 关闭与关机"]
    APP["dx-app<br/>入口与参数: --fix-display / --minimized / --stream"]
    SESSION["dx-session<br/>会话状态机 / 看门狗 / 恢复 / 流服务"]
    MEDIA["dx-media<br/>采集进程编排 / DroidCapture sidecar / ffmpeg<br/>背压 / 逐 AU 时间戳 / IDR"]
    DEVICE["dx-device<br/>adb / 设备 / reverse / APK"]
    DISPLAY["dx-display<br/>CCD / 模式 / 拓扑 / VDD / repair<br/>--fix-display 轻量入口"]
    INPUT["dx-input<br/>TouchServer / 手势 / SendInput 注入"]
    UPDATE["dx-update<br/>检查 / 下载 / 校验 / 安装器握手"]
    PROTO["dx-protocol<br/>DXS3 / 上行 / 触摸 9B / 时钟 / 测试向量"]
    CORE["dx-core<br/>配置 / 路径 / 日志 / 时钟 / 错误 / 版本"]
  end
  ANDROID["Android 客户端（Java 保留）<br/>MainActivity / StreamClient / VideoDecoder / InputClient"]
  SIDE["DroidCapture.exe（C++17 + NVENC）<br/>ffmpeg 回退"]
  VDD["Windows VDD 驱动 MttVDD<br/>C:\\VirtualDisplayDriver"]
  WIN["Windows / PnP / CCD / UIPI / WebView2 Runtime"]
  GH["GitHub Releases"]
  WEB <-->|"snapshot/logs/act/win/drag<br/>(pywebview 兼容 shim 或 Rust IPC)"| SHELL
  APP --> SHELL
  APP --> SESSION
  APP --> UPDATE
  APP --> DISPLAY
  SHELL --> SESSION
  SHELL --> UPDATE
  SHELL --> CORE
  SESSION --> MEDIA
  SESSION --> DEVICE
  SESSION --> DISPLAY
  SESSION --> INPUT
  SESSION --> PROTO
  SESSION --> CORE
  MEDIA --> SIDE
  MEDIA --> CORE
  DEVICE --> CORE
  DISPLAY --> VDD
  DISPLAY --> WIN
  DISPLAY --> CORE
  INPUT --> PROTO
  INPUT --> WIN
  INPUT --> CORE
  UPDATE --> GH
  UPDATE --> CORE
  PROTO --> CORE
  ANDROID <-->|"27183 视频 / 27184 触摸<br/>adb reverse"| SESSION
  SESSION --> ANDROID
  SHELL --> WIN
```

### 7.2 crate 划分与职责（10 + xtask）

| crate | 职责 | 主要依赖/边界 | 主要保留策略 |
|---|---|---|---|
| **dx-core** | 配置 schema/版本/迁移、路径与数据目录、日志（含轮转与 boot/apply log）、时钟（monotonic/us）、错误类型、版本/i18n 基础、通知类型定义 | 仅 std + 少量 Windows API；不依赖其他 dx crate | 兼容现有 44 键；新增 `theme`/`auto_extra` 等；旧 `~/.droidextend`/`data_dir.txt` 迁移 |
| **dx-protocol** | DXS3 视频头、`DXH1/DXP1/DXU1/DXL1/DXK1` 编解码、触摸 9 字节 `<BHHI>`、时钟偏差/drift 辅助、协议测试向量与兼容测试 | 依赖 dx-core（Clock/Error）；纯逻辑优先，便于单测 | 协议先冻结为测试向量；新增能力协商不得破坏旧 APK；触摸 9B 兼容 |
| **dx-device** | adb 子进程封装（超时/取消/kill/回收）、设备发现、`screen_portrait`/`physical_size`、reverse 管理、APK 版本读取/安装/更新确认、USB/HDC 诊断 | 依赖 dx-core；可注入 `AdbTransport` 做单测 | `adb.exe` 保留；reverse 只维护自己的端口（避免 `remove_all` 误清） |
| **dx-display** | `win_display`（CCD/DEVMODE/模式/拓扑/DPI）、`vdd` 状态/安装/卸载/启停/模式 XML/重载/重启、`repair`、自愈与 `--fix-display`；PnP 设备归属统一按 HardwareIds/monitor id | 依赖 dx-core；Win32/SetupAPI；脚本/nefcon 作为可替换后端 | VDD 驱动保留；`MttVDD` 识别不靠固定实例号；模式表上限 90；`.dx-running` 清理；关机 2 秒预算 |
| **dx-media** | 管理 `DroidCapture.exe`/ffmpeg 子进程；参数拼装；Annex-B/长度前缀读取；有界队列（≤6）与背压；逐 AU 时间戳；IDR 请求；崩溃重启/降级；编码器 probe/select；未来 `CaptureBackend` trait 下可接 Rust DDA/NVENC 实验 | 依赖 dx-core；不依赖 UI/会话 | **先保留 C++ sidecar 与 ffmpeg**；不重写 NVENC/FFmpeg；结构化输出 native `perf` |
| **dx-input** | 27184 监听、单活跃连接、9B 记录切分/连续 MOVE 折叠、手势/双击状态机、`MouseInjector` trait 与 Win32 `SendInput` 实现、DPI/物理桌面映射、看门狗/卡键释放、NOTICE 强类型 | 依赖 dx-protocol、dx-core；Win32 | 协议 9B 兼容；单连接接管前先 release 旧状态；修复运行中开关/托盘释放；后续考虑认证握手 |
| **dx-session** | 会话状态机（Idle/Starting/Streaming/Stopping/…）、`StreamServer`（accept/握手/单写者/uplink/超时/背压）、pump、`_keep_link`、capture watchdog、display/device 编排、时钟与恢复；所有异步操作可取消 | 依赖 dx-protocol/dx-device/dx-display/dx-media/dx-input/dx-core | 保留旧 `DXS3` 与迟到 hello 兼容；发送路径单写者 + 独立超时，避免共享 socket timeout；显式状态转换而非隐式 Event 竞态 |
| **dx-update** | GitHub Releases 查询、预发布排序、资产选择、SHA-256/大小/MZ/白名单校验、下载取消/进度、验签（待定方案）、`apply_update` 启动/结果回执、`update_dir` 策略、旧版兼容 | 依赖 dx-core；HTTP 用 WinHTTP/无 Tokio | 保留资产名 `DroidExtend-Setup-*.exe` 与 `/releases/latest` 响应兼容；Inno 安装器保留；新增签名与回执；`--dry-run` 无副作用 |
| **dx-shell** | Win32 窗口/消息循环、WebView2 环境与控制器、HTML 前端内嵌与加载、pywebview 兼容 shim（或 Rust IPC）、标题栏/DPI/主题、托盘、单实例、关闭/退出/关机 hook、`Bridge` 类型化命令、boot log、WebView2 检测、`--minimized`/`--stream` 由 app 组装 | 依赖 dx-core/dx-session/dx-update；WebView2 COM | HTML/CSS/JS 原样保留；标题栏方案待运行时确认后决策（hybrid vs 全 HTML/原生）；桥接白名单/最小暴露面；补 `WM_DPICHANGED` 与幂等关闭 |
| **dx-app** | 入口与参数解析、启动顺序、组合根、`--fix-display` 轻量 bin（不链接 WebView2/CLR，保证关机和修复路径轻量）、日志/异常兜底 | 依赖 dx-shell/dx-session/dx-update/dx-display/dx-device/dx-core | 保留 `--fix-display`、`--minimized`、`--stream`；单实例先于重量级初始化 |
| **xtask** | `cargo xtask version/build/release/provision/check`：单一版本源、三处同步、Android 构建、PyInstaller/Inno 调用、校验、notes/CHANGELOG 门禁、发布 API、工具链固定与校验 | 依赖构建工具/外部命令；不放运行时 | 取代 `release.py`/`android/build.py`/`provision2.py`；保留 PS/bat 驱动脚本、Inno、Android 工具链；修复 `git add -A`、stale 产物、同名资产、notes 校验等 |

### 7.3 依赖关系图（禁止循环）

```mermaid
flowchart TD
  APP[dx-app] --> SHELL[dx-shell]
  APP --> SESSION[dx-session]
  APP --> UPDATE[dx-update]
  APP --> DISPLAY[dx-display]
  APP --> DEVICE[dx-device]
  APP --> CORE[dx-core]
  SHELL --> SESSION
  SHELL --> UPDATE
  SHELL --> CORE
  SESSION --> PROTO[dx-protocol]
  SESSION --> MEDIA[dx-media]
  SESSION --> DEVICE
  SESSION --> DISPLAY
  SESSION --> INPUT[dx-input]
  SESSION --> CORE
  UPDATE --> CORE
  MEDIA --> CORE
  DEVICE --> CORE
  DISPLAY --> CORE
  INPUT --> PROTO
  INPUT --> CORE
  PROTO --> CORE
```

无环：`dx-core` 是叶子；`protocol` 只依赖 core；`session` 是唯一依赖 media/device/display/input 的编排层；`shell` 只依赖 session/update/core；`app` 组合所有。`dx-display` 不依赖 `dx-session`；`dx-media` 不依赖 `dx-display`；`dx-input` 不依赖 `dx-media`。

### 7.4 接口、错误、所有权与线程模型

**关键 trait/API 草案**（接口名在实现时可调整，语义不可含糊）：

```rust
// dx-core
pub trait Clock: Send + Sync {
    fn now_us(&self) -> u64;          // monotonic microseconds
}
pub enum DxError {
    Config(String), Path(String), Io(std::io::Error),
    Adb { code: Option<i32>, msg: String },
    Display(String), Vdd(String), Capture(String),
    Protocol(String), Input(String), Update(String),
    Shell(String), Timeout { what: &'static str, ms: u64 },
    Cancelled, Unsupported(String),
}
pub type Result<T> = std::result::Result<T, DxError>;

// dx-media
pub trait CaptureBackend: Send {
    fn start(&mut self, cfg: &CaptureConfig, sink: FrameSink) -> Result<()>;
    fn request_idr(&self) -> Result<()>;
    fn stop(&mut self, timeout: Duration) -> Result<()>;
    fn stats(&self) -> CaptureStats;
}

// dx-display
pub trait DisplayBackend: Send + Sync {
    fn status(&self) -> VddStatus;
    fn ensure_on(&self) -> Result<()>;
    fn attach(&self, req: &AttachRequest) -> Result<AttachedDisplay>;
    fn detach(&self, name: &str) -> Result<()>;
    fn cleanup_orphans(&self, budget: Duration) -> Vec<String>;
    fn set_enabled(&self, on: bool) -> Result<()>;
}
pub trait VddProvisioner: Send + Sync { /* install/uninstall/modes/reload; scripts or native Win32 */ }

// dx-input
pub trait MouseInjector: Send {
    fn down(&mut self, nx: u16, ny: u16);
    fn move_to(&mut self, nx: u16, ny: u16);
    fn up(&mut self, nx: u16, ny: u16);
    fn right_click(&mut self, nx: u16, ny: u16);
    fn scroll(&mut self, dx: i16, dy: i16);
    fn release(&mut self, why: &str);
    fn set_rect(&mut self, rect: Rect);
    fn set_device(&mut self, device: Option<String>);
}

// dx-session
pub enum SessionCommand { Start(StartRequest), Stop { restore_display: bool, vdd_off: bool }, Retarget(RetargetRequest), Shutdown }
pub enum SessionEvent { State(State), Stats(StatsSnapshot), Notice(PhoneNotice), Fatal(String), DisplayChanged(Rect), ClientChanged(ClientInfo) }
```

- **错误模型**：每个 crate 产生自己的 `DxError` 变体，跨边界统一为 `DxError`；面向用户的消息与诊断详情分离（UI 只看用户消息，日志留完整错误链）；禁用 `unwrap/expect` 处理外部输入/OS 调用；所有阻塞操作带超时/取消；资源释放错误记录但不覆盖主错误。
- **所有权**：Win32 句柄用 `OwnedHandle`/RAII；WebView2 COM 对象由 `dx-shell` 的 UI 线程独占，`CoInitializeEx`/`CoUninitialize` 成对；子进程 `Child` 由 `dx-media`/`dx-device` 拥有，停止必须 kill + wait + 超时兜底；GPU/NVENC 资源全部留在 `DroidCapture.exe` 内，Rust 不直接持有 D3D 资源；`Session` 拥有 `StreamServer`/`TouchServer`/采集句柄，状态转换期间独占写权。
- **线程模型（无 Tokio）**：

| 线程 | 职责 | 备注 |
|---|---|---|
| UI 主线程 | Win32 消息循环 + WebView2 STA + 标题栏/DWM/托盘回调 | 不做阻塞 I/O；桥接请求投递到会话线程或工作线程 |
| 会话监督线程 | 状态机、启动/停止、看门狗、`keep_link`、事件分发 | 核心串行化点；命令用有界 channel；停止/退出有超时 |
| 流服务 | accept + 单活跃客户端 + 读 uplink + 单一写者（发送） | **同一 socket 只有一个写者**；发送用非阻塞/分片 + 独立超时；不再让上行线程改 timeout |
| 采集 | 子进程 stdout reader + 有界队列 + 时间戳；采集进程崩溃监控 | 队列容量固定（默认 6）；背压显式；native stderr `perf` 结构化解析 |
| 触摸 | 单活跃连接读线程 + 看门狗 + 注入（可按状态机串行） | 新连接接管先 release 旧状态；EOF 只释放本连接持有的状态 |
| 更新/构建 | 下载、校验、安装器启动/回执 | 可取消；进度通过事件回 UI |
| 托盘 | 消息窗口/菜单线程 | 与现有 ctypes 托盘等价 |

- **通道与同步**：`crossbeam_channel` 做线程间事件/命令/有界帧传递；小范围共享状态用 `parking_lot::Mutex`，**不在持锁期间调用 Win32/子进程/网络**；帧数据尽量以所有权移动（`Arc<[u8]>` 或 `Bytes`）避免复制；UI 快照由会话线程生成不可变快照。
- **资源生命周期与关闭顺序**：
  1. 启动：先单实例 → 读配置/迁移/日志 → 若 `--fix-display` 走轻量路径 → UI → 托盘 → `--minimized/--stream`。
  2. 建立流：标记 `.dx-running` → 显示/VDD → 设备/APK/reverse → 采集启动 → 服务监听 → 客户端握手。
  3. 停止流：停止接受新连接 → 停止采集并回收子进程 → 关闭手机连接 → 释放触摸按键 → 停止触摸服务 → 按策略 detach 显示 → 按档位关 VDD → 清理 reverse/adb → 删除 `.dx-running`。
  4. 退出：UI 隐藏后执行上述清理（带总预算与日志），最后 `view.destroy()`，等待关键线程（建议按阶段设上限，不能 30 秒一刀切）；关机 hook 使用 fast 路径，2 秒内释放显示/节点，不清 adb 也允许。
  5. 异常恢复：`.dx-running` 标记在显示变更前写入、正常清理后删除；启动自愈按 **HardwareIds** 清理，禁止固定实例 id；自愈完成前禁止用户“开始”并发的隐式竞态（用显式 Future/Event 与状态机，而非已 set 的 Event）。

### 7.5 兼容策略与保留/封装

- **协议**：视频 `DXS3`、握手 `DXH1/DXP1`、上行 `DXU1/DXL1/DXK1`、触摸 9 字节先原样兼容；协议解析与生成全部用测试向量固定；新增能力（认证、能力协商）必须允许旧 APK 继续工作；禁止在未同步 Android 的情况下单边改 9B 触摸格式或滚动单位。
- **配置**：保持现有 44 键 JSON；增加 `schema_version`、备份（`.bak`）与迁移；新增/恢复 `theme`、`auto_extra`；严格 bool/int 解析；保留未知键（或显式迁移），避免升降级丢键；迁移旧的 `~/.droidextend` 与 `data_dir.txt`。
- **更新/安装**：保持资产名 `DroidExtend-Setup-<ver>.exe`、release 正文校验表格式、Inno 的 AppId/安装目录/`--fix-display` 快捷方式/驱动保留语义；新增签名/回执/可取消；不能破坏旧客户端 `check()`/`pick_asset()`。
- **保留清单**：Android Java/Kotlin；`DroidCapture.exe`（**冻结二进制**，前提是源码/头文件仍不可复现构建；见 §11 Q2）；FFmpeg/NVENC（不重写）；`MttVDD` 驱动、nefcon、PS/bat 驱动脚本；Inno Setup；前端 HTML/CSS/JS；`adb.exe`。

### 7.6 ADR 清单（需逐项记录）

| ADR | 决策 | 需要确认/证据 |
|---|---|---|
| ADR-001 | 无线程运行时（无 Tokio），OS 线程 + crossbeam/parking_lot | 已有 §2 设计；阶段 1 复核 |
| ADR-002 | 保留 HTML/CSS/JS，Rust 宿主注入 pywebview 兼容 shim 或改 Rust IPC | 阶段 7 前确认迁移方式；先跑通契约测试 |
| ADR-003 | `DroidCapture.exe` 先保留 sidecar；Rust 采集器作为独立实验 | 需用户确认（§11 Q2）；阶段 5 决策门 |
| ADR-004 | 视频/触摸协议冻结与版本化策略 | 先写测试向量；认证/滚动统一需 Android 配套 |
| ADR-005 | 配置 schema v1、迁移、未知键、备份策略 | 需确认旧迁移与升级/降级兼容 |
| ADR-006 | VDD 通过现有脚本/nefcon 还是直接 Win32/SetupAPI；归属识别只按 HardwareIds/monitor id | 阶段 4 真机验证；禁止 `ROOT\DISPLAY\0001` |
| ADR-007 | 关闭/退出/恢复状态机与 `.dx-running` 语义 | 阶段 7 验收；关闭异常必须能退出 |
| ADR-008 | 更新签名方案与安装回执 | 需用户选择 Authenticode vs 内嵌签名；阶段 9 |
| ADR-009 | 最终移除 Python 运行时/开发工具；迁移期旧 Python 仅作 oracle | 已确认方向；阶段 10 执行 |
| ADR-010 | 标题栏方案：保留 hybrid GDI+挖洞 vs 全 HTML/原生标题栏 | 先运行时验证；需产品确认 UI 观感 |
| ADR-011 | 本地 27184 认证/权限模型；是否拆分提权 helper | 需决定；阶段 0/6/8 |
| ADR-012 | Rust 工具链：MSVC（本机已有）vs GNU；CI 构建矩阵 | 需在阶段 1 前确认并安装 rustup |
| ADR-013 | 发布工具链固定与校验（Android SDK/R8/Inno/PyInstaller/依赖哈希） | 阶段 9；影响 `xtask provision` |

---

## 8. 三种迁移路线对比

> 评分是定性比较，不是精确数据；不含虚构的工期/百分比收益。

| 维度 | **路线 A：一次性重写 Windows 主机端核心** | **路线 B：分模块渐进迁移（推荐）** | **路线 C：保留现状，只修关键问题** |
|---|---|---|---|
| 范围 | 保留 Android/驱动/原生依赖，但主机核心在独立分支一次性重写后替换 | 旧 Python 继续可运行作 oracle；按 crate/模块逐个替换，最终移除 Python | 保留 Python 主机，只修 H/M 级问题（VDD 归属、并发、更新、触摸、安全等） |
| 交付风险 | **高**：同时改变采集编排、会话、显示、GUI、更新，故障定位困难；最终一次性验收 | **中**：每阶段小步替换、可对照、可回滚；阶段间依赖顺序已规划 | **低**：改动小、可逐项验证 |
| 工作量 | **大**：所有模块同时实现+联调+回归 | **中-大**：总工作量与 A 接近，但分摊、可停顿；旧实现维护成本短期增加 | **小-中**：只修问题，无法实现“无 Python/Rust 核心”目标 |
| 可回滚性 | **差**：一次大替换，回滚等于放弃整版 | **强**：每个阶段有独立 tag/feature flag；阶段 10 前 Python 版本可随时回退 | **强**：小改动回滚容易 |
| 功能兼容 | **中-低**：大爆炸期间难以逐项对照旧行为 | **高**：旧版作为 oracle，逐模块验收；协议/配置/更新兼容可测 | **最高**：不改架构，仅修缺陷 |
| 维护收益 | 高（最终） | 高（逐步兑现；每阶段可维护性提升） | 低（架构与 Python 问题仍在，补丁会继续累积） |
| 内存安全收益 | 高（最终） | 高（逐模块兑现） | 无/低（仍为 Python + C++） |
| 性能收益可验证性 | **低-中**：大版本同时变太多，难以归因；容易把环境/噪声当收益 | **高**：可对每个模块做 A/B 与 A/A 噪声底；主机层/采集层分开验证 | **中**：可测量单个修复，但没有 Rust 迁移收益 |
| 对单人开发者适合度 | **低**：长期不可发布分支，进度/风险压力大 | **高**：每阶段可汇报/验收，可随时停；与你的“每阶段汇报”习惯匹配 | **高**：但目标不一致（你已明确最终不保留 Python） |
| 结论 | 不推荐 | **推荐** | 仅作为过渡/保底；不能作为终点 |

### 8.1 推荐路线及理由

**推荐路线 B。** 它不是“折中不做”，而是把路线 A 的目标（Windows 主机核心 Rust、最终无 Python）拆成 **可对照、可回滚、可测量** 的阶段：

1. **先有基线和 oracle**：旧 Python 版本继续可运行，阶段 0 建立性能/功能基线；每个 Rust 模块都能与旧版同场景比较。
2. **先做低耦合、高收益模块**：配置/协议/ADB/更新（阶段 1–3、9 的部分）类型清晰、易单测、安全收益明确；再啃显示与 GUI 的高风险部分。
3. **每阶段用 beta 发布验证**：符合你之前“迁移期只发 beta、每阶段汇报等验收”的约束；旧版本仍可作为回退。
4. **风险最高的 GUI/驱动不阻塞前期收益**：VDD/显示和 WebView2 窗口壳放后，但阶段 0/4 要真机验证；避免在未验证标题栏与设备归属前大改。
5. **最终阶段再移除 Python**：保证在整个迁移期旧实现不被删除/破坏，符合主方案总则；最终验收通过后才在阶段 10 删除旧主机与 Python 工具。

**其他路线的主要代价**：

- 路线 A 的代价：长期大分支、无法逐项定位回归、性能收益不可归因、单人对多线程/Win32/WebView2/更新链同时出错的风险过高；一旦阶段末验收失败，回滚代价最大。
- 路线 C 的代价：不满足“最终 Rust 核心、不保留 Python”的目标；H1/H3/H5/H6/H7 等架构/生命周期问题只能打补丁，长期维护成本继续上升；但其中很多修复应作为阶段 0/各阶段的首批验收项吸收进 B，而不是留到重写后。

### 8.2 第一阶段具体范围（进入实施前）

**阶段 0（基线与准入冻结，不写替换代码）**：

1. 建立性能基线工具与第一轮数据（见 §10 P0）：环境/哈希/链路自动记录、逐帧原始样本（先旧口径，补采集/编码时间戳字段）、A/A 噪声底、20s×5 轮、静态/动态/1080p60/2560×1600@120；保存原始日志。
2. 冻结协议测试向量：视频 `DXS3`、`DXH1/DXP1/DXU1/DXL1/DXK1`、触摸 9B 全部 action、时钟偏差/drift、异常/截断/迟到 hello 场景。
3. 冻结配置兼容清单：44 键当前默认值/类型/范围/落盘行为、设置迁移链、`theme`/`auto_extra` 当前缺陷、旧数据目录场景。
4. 冻结功能清单/验收矩阵：启动、关闭、托盘、单实例、`--fix-display`、`--minimized`、`--stream`、extend/mirror、retarget、APK 更新、更新检查/下载/安装、卸载/自启、触摸手势/坐标、诊断/日志/导出、光标检测、测速/通知等。
5. 完成待决问题（§11）并记录 ADR；确认 Rust 工具链、CI 方案、标题栏/签名/权限策略。
6. 把 §6 中“必须立即修”的项列为旧版维护清单或 Rust 阶段验收项（建议迁移期旧 Python 只修阻塞性缺陷，不新增功能；具体哪些现在修由用户确认）。
7. 建立 `xtask`/workspace 的空壳与 CI 基线（不替换发布流程），验证 Rust 工具链能编译最小程序、能跑单测。

**阶段 0 退出条件**：基线数据可复现并通过 A/A 噪声检查；协议/配置/功能矩阵获用户确认；§11 的阻塞问题有答案；旧版 2.4.9 基线可随时运行；未修改量产代码（除经批准的必要修复外）。

### 8.3 需建立的基准（对应 §10）

- 旧口径延迟（reader→release 前）与拆分指标（net/iq/codec/dec）；**新增**逐 AU 采集/编码时间戳和真正 present 时间（校准后作为新口径并列）。
- 采集/编码微基准：native vs ddagrab vs gdigrab、NVENC/HEVC/H.264、预设/码率、编码耗时/采集间隔/重复帧。
- 资源：主机进程树 CPU、RSS、GPU/NVENC 利用率、显存、温度；手机温度/电量（可选）。
- 启动/停止/连接建立、断连恢复、40 分钟稳定性、丢帧/跳过/clock-fix 事件计数。
- 触摸：隧道到达延迟（批量 5400B 与逐条 9B）、注入耗时、可选触摸→显示相机校准。
- 所有基准均带环境/哈希/线材/配置/APK 记录；阈值在 S1 后冻结（§10）。

### 8.4 退出/回滚条件

- **阶段级退出**：每阶段满足主方案 §17 验收（方案确认、可编译、测试实际运行并报告、旧版兼容影响、资源/错误审查、文档更新、无范围外改动、人工验收）；性能/功能指标不低于阶段冻结阈值；无新增 Critical/High 未解释问题。
- **回滚触发**：阶段验收失败、出现无法解释的延迟/帧率回归、旧协议/配置/更新兼容失败、真机稳定性问题、清理不干净；回滚到上一阶段 tag，保留问题报告；旧 Python 主机在各阶段均可重新启用。
- **最终切换回滚**：阶段 10 前始终保持 `main` 可发布旧版；3.0.0 正式切换后保留 2.4.9 安装包与旧分支 tag，必要时可退回。
- **不可逆点**：只有阶段 10 验收通过后才删除 Python 主机/工具与旧代码；VDD 驱动不卸载；用户数据迁移做备份（`.bak`）并可恢复。

### 8.5 哪些新证据会改变推荐

- 如果阶段 0 复测显示旧版延迟/帧率已经非常接近物理下限，且 Rust 主机层不能带来可测收益、而维护成本主要来自显示/GUI 而非 Python → 可把路线 B 收缩为“只重写配置/协议/更新/工具链 + 修关键缺陷”，暂缓采集/显示/GUI 的 Rust 迁移；但仍可保留“最终无 Python”作为后续目标。
- 如果 VDD/Win32 显示在 Rust 中无法稳定复现（多显卡/多虚拟屏/UAC/关机 2s 预算）且风险高于收益 → 保留现有 Python/PS/nefcon 显示层作为受控 sidecar，仅重写其他核心模块（不违背“最终无 Python 运行时”可有条件评估；需用户确认）。
- 如果 WebView2 宿主/标题栏迁移导致显著 UX/稳定性回归 → 保留 pywebview/旧 GUI 更久，或先改标题栏方案，再继续；不要在未验证标题栏前强推。
- 如果缺少可测试设备/无法安装驱动/无法建立基线 → 暂停阶段 4–8；先补测试环境。
- 如果用户不需要“最终移除 Python”，路线 C 的性价比会上升；但当前用户已明确要求不保留 Python，故仍推荐 B。
- 如果 Rust 工具链/CI/依赖（webview2-com、windows crate、COM 绑定）在 Windows 构建上出现不可接受的复杂度/体积/编译时间 → 重新评估 GUI 迁移时机（可保留 pywebview 作为过渡更久），但核心协议/配置/更新/ADB 等仍可 Rust 化。

---

## 9. 推荐阶段顺序、验收条件与回滚策略

### 9.1 主方案阶段 0–10 的细化和审计修订

| 阶段 | 范围（关键改动） | 主要风险/注意 | 验收（DoD，除 §17 通用项外） | 回滚 |
|---|---|---|---|---|
| **0 基线与功能清单** | 按 §10 P0 建基线；环境/哈希/链路记录；协议/配置/功能/兼容矩阵；ADR；确认 §11；Rust 工具链/CI 准备；旧版仅修阻塞缺陷 | 没有可靠基线就测不出 Rust 收益；设备/驱动状态要先记录 | 基线报告（原始数据、A/A 噪声底、配置生效值）；协议向量/配置键/功能清单冻结；ADR 签署；用户验收 | 无产品代码变更 |
| **1 Rust Workspace 与应用骨架** | 10 crate 空壳 + xtask 骨架；`dx-core`（配置/路径/日志/时钟/错误/版本）单元测试；最小可执行程序；CI `cargo fmt --check` / `clippy -D warnings` / `test`；不替换发布 | `dx-core` 要兼容 44 键与旧迁移；不提前引入重依赖；MSVC/GNU 决策 | 现有配置 fixture 往返一致；损坏/迁移/并发保存测试；最小程序可编译/单测实际输出；旧版未受影响 | 删除分支/回退 commit；旧版继续 |
| **2 ADB 与 Android 设备管理** | `dx-device`：adb 子进程（超时/取消/kill/回收）、设备发现、方向/尺寸、reverse 管理、APK 版本/安装/更新确认、HDC/USB 诊断；假 adb 单测 + 真机测试 | 多设备、USB 模式、华为/HDC、APK 签名不兼容；不要误清其他工具 reverse | 单元测试 + 真机连接/断开/重连/APK 旧→新/不兼容重装；与旧版同场景对照；错误信息人话；无残留进程 | 保持旧 `host/adb.py`；阶段 tag |
| **3 通信协议与会话管理** | `dx-protocol` 测试向量；`StreamServer` 重构（单写者、独立超时、无共享 socket timeout、迟到 hello/旧 APK 兼容、完整统计）；`dx-session` 状态机、`keep_link`、capture watchdog；双实现对照 | 手机端不能改坏；握手/时钟/drift；大帧/慢链路；旧 APK `DXS3` 兼容；`--minimized/--stream` 生命周期 | 向量测试全过；旧 APK 与新服务互通；断连/重连/迟到 hello/无采集断链场景；20s 流稳定；发送超时/大 IDR 不误断；旧版并行对照 | 旧 server/session 仍在；beta 可回退 |
| **4 虚拟显示器控制** | `dx-display`：CCD/DEVMODE/模式/拓扑/DPI；VDD 状态/安装/卸载/启停/模式 XML/重载；`repair`；`--fix-display` 轻量 bin；统一按 HardwareIds/monitor id 归属，删除 `ROOT\DISPLAY\0001`；恢复回滚/重试 | 多显卡/多虚拟屏/第三方虚拟屏；UAC 取消；模式表 ≤90；关机 2 秒；拓扑记忆；不要破坏现有 `C:\VirtualDisplayDriver` | 真机（含 ≥2 第三方虚拟屏）证明只操作 MttVDD；UAC 取消/无管理员/缺文件/节点残留；extend/mirror/retarget/stop/detach/自愈/`--fix-display` 全过；模式/刷新率/位置校验；`vdd_install.ps1` 假阳性修复 | 旧 `vdd.py`/`win_display.py`/脚本保留；可切回旧版 |
| **5 桌面采集与视频编码** | 先做 `dx-media` 编排：进程/参数/背压/逐 AU 时间戳/结构化 native perf/IDR/降级；保持 `DroidCapture.exe` 与 ffmpeg 为后端；**决策门**：是否投入 Rust DDA/NVENC（单独 ADR/基准后再定）；修复发送/延迟测量链 | 高风险：GPU 生命周期、DDA 丢失/设备变化、NVENC 参数/驱动、颜色/光标、原生不可复现构建；不要顺手改编码器 | 采集 FPS/新内容帧占比/编码耗时/GPU 占用/延迟拆分与旧版对照；native/ffmpeg 回退；崩溃/设备丢失恢复；逐帧时间戳可加总；A/A 噪声内 | `dx-media` 可回退到旧 capture；C++ sidecar 不动 |
| **6 触摸反控与坐标映射** | `dx-input`：TouchServer/注入/手势/双击/看门狗；单活跃连接；修运行中开关、NOTICE 强类型、托盘释放；DPI/物理桌面/多屏/裁切；保持 9B 协议；安全加固（认证/来源）单独 ADR | 坐标/缩放/横竖屏/cover/DPI；SendInput/UIPI；旧 APK 兼容；认证改动需要 Android 配合 | loopback 单测（溢出/旧连接/重连/多指）+ 真机手测（点/拖/双击/右键/滚轮/长按/双指）；运行中开关/托盘/断连释放；与旧版坐标一致性；安全评审 | 可切回旧 `touch.py`；APK 保持兼容 |
| **7 GUI 与应用集成** | `dx-shell`：WebView2 宿主/桥接 shim、26/28 个 act 契约；窗口/标题栏/DPI/主题/托盘/单实例/关闭/退出/关机 hook；前端原样复用；修复 close/ask/reset/update 死路/条款 fail-open/日志轮询；按 ADR-010 决策标题栏 | **最高风险 UI 阶段**：标题栏命中、DWM/DPI、WebView2 生命周期、与 pywebview 行为差异、管理员权限；先用运行时验证；不要同时重写前端与宿主 | 契约测试 + 界面截图/交互回归（8 页/模态框/日志/更新/条款/托盘/单实例/关闭/关机/DPI 跨屏）；启动/关闭时间、稳定性；与旧 UI 直观对照；无 CSS/JS 回归 | 旧 pywebview 路径保留（可由 feature/旧 exe 回退） |
| **8 Android 客户端适配** | 默认不改 Java；仅在阶段 4–7 发现必须的兼容项（协议 v2/认证握手/滚动归一化/必要的前台服务/保活）时做最小修改；旧 APK 兼容窗口 | Android 真机/厂商省电/后台策略；MediaCodec 差异；APK 版本兼容 | 旧 APK + 新主机、新 APK + 旧主机（如需要）矩阵；后台/切前台/锁屏；真机手势/坐标回归；APK 签名/升级兼容 | 保留旧 APK；协议双栈；失败回退旧 APK |
| **9 打包/安装/升级/卸载** | Rust `xtask` 取代 `release.py`/`android/build.py`/`provision2.py`；保留 Inno/PS/bat/驱动脚本；单一版本源；固定工具链/哈希；CI 构建 APK/exe/installer；签名/更新回执/取消/回滚；迁移/卸载/自启修复；清理文档 | 真实 UAC/升级/卸载；旧 2.4.9 用户升级；资产名/更新协议兼容；token 删除风险；Android keystore 管理；时间/成本 | 干净 VM 全量安装/升级/卸载/重装；旧 2.4.9 → 新版；静默更新/失败/取消/篡改/断网；自启任务与 token 清理；`requirements` 工具链固定；CI 全链路；`release --dry-run` 零副作用；文档门禁 | 旧 `release.py` 保留作对照/回退；旧安装包可重装 |
| **10 全面回归与切换** | 功能—测试—结果—证据矩阵；旧/新 A/B 性能与资源最终对照；删除 Python 运行时/旧 host/开发工具；归档旧实现；3.0.0 发布；卸载旧数据迁移验证 | 最后删除 Python 的门槛要高；不能漏掉 `--fix-display`/更新/驱动等边缘；要确保旧用户能升级 | 全部功能矩阵通过；性能/资源非劣（按冻结阈值）；40min 稳定；旧版升级/回退演练；无 Python 依赖；用户验收 | 阶段 10 前旧版始终可回退；3.0.0 后保留并保留 tag/安装包 |

**顺序说明**：阶段 2/3/4 的顺序可微调（协议测试向量与 ADB 可并行，但 `dx-session` 需等两者接口稳定）；阶段 5 的“编排层”可先于完整显示迁移做部分实验，但正式接入放在阶段 4 之后；阶段 8 不应提前变成 Android 重写；`xtask` 的骨架可在阶段 1 建立，但正式取代发布流程在阶段 9。每个阶段都必须能在旧版仍可发布的前提下独立 demo/验收。

### 9.2 准入标准核对（补充提示词 §6）

| 标准 | 状态 | 说明 |
|---|---|---|
| 已确认入口和启动流程 | ✅ 已确认 | `host/webui/main.py`；旧 `host/app.py` 为遗留 |
| 已确认主机端与 Android 边界 | ✅ 已确认 | 27183/27184 + adb reverse；9B/视频协议 |
| 已确认真实采集/编码/传输/解码链路 | ✅ 已确认（部分需实测） | §4；drain 策略/发送阻塞/真实 present 需真机 |
| 已确认 VDD 与系统 API 职责 | ✅ 已确认（部分需实测） | §3.3；多适配器/UAC/拓扑需实机 |
| 已整理功能/配置/协议兼容清单 | ◐ 部分 | 本文列出要点；阶段 0 冻结为机器可读/测试向量 |
| 已建立至少一条可复现基线 | ❌ 未建立 | 当前只有历史手工数据；§10 P0 必须先做 |
| 已明确 Rust 迁移范围 | ◐ 建议已提出 | §1/§8；待用户确认 |
| 已有目标架构/crate 边界/依赖方向 | ✅ 已有（§2 + 本文修订） | 待用户确认；工具链/标题栏等 ADR |
| 已制定分阶段测试/回滚/验收机制 | ✅ 已制定（§9） | 需每阶段人工验收 |
| 审计报告没有把推断冒充事实 | ✅ 本文标注证据等级 | 未执行项均标注 |

### 9.3 回滚策略总则

1. **分支/tag**：`rust-rewrite` 独立分支；阶段 0–10 每阶段打 tag；可随时回到上一阶段或旧 `main`（2.4.9）。
2. **旧实现不删**：阶段 10 前保留 `host/` Python 与旧入口可运行；需要时通过构建开关/旧安装包回退；Rust 模块按 feature 逐步接入。
3. **配置/数据可逆**：新配置 schema 带版本，保存前备份；迁移失败保留旧文件；卸载/更新不删除用户数据除非明确确认；VDD 驱动不卸载。
4. **协议不破坏**：Android APK 与主机保持向后兼容；新增认证/能力协商用兼容握手，旧 APK 仍能连接（或明确最低版本并要求用户更新，且不能悄悄断连）。
5. **更新/安装可回退**：旧安装包与旧 exe 保留；新更新失败可重装旧版；`.dx-running` 清理可在旧版/新版通用。
6. **验收门禁**：每阶段报告必须含实际运行的测试/基准/真机结果；未测项标“未验证”，不能只写“已编译”。任何阶段不达标就不进入下一阶段。

---

## 10. 性能基线与对比测试计划（设计稿，尚未执行，不编造数据）

### 10.1 关键结论：现有数据不能直接作为 Rust 验收基线

1. **现有测的不是“采集→上屏”**：当前 latency = 主机 reader 读到编码字节 → 手机 `releaseOutputBuffer` 前（§4.1）；采集、GPU 转换、NVENC 编码、管道前等待、Surface 合成/vsync/真正 present 都不在口径内；同 chunk 多 AU 共戳。
2. **没有可重复的自动化基准**：`tools/latency.py` 单次 22 秒、打印原始 logcat、过滤器已过期，无解析/汇总/轮次/预热/原始数据；`e2e.py`/`exe_e2e.py` 是功能/视觉验证；tests 无性能测试。
3. **没有资源数据**：没有 CPU/GPU/RSS/内存/温度/功耗采集；README 仅“GPU 百分之几到十几”的定性描述。
4. **没有噪声底/分位数/样本管理**：历史数字多为单机手动、单次或少量轮；2.0.0 对照样本仅 9–26 个；2.1.1 的 40min 长稳是手动的；无原始样本可重算。
5. **历史数据只是方向参考**（以下均为仓库历史记录，**非本次实测**）：

| 历史数据（仓库记录） | 条件/来源 | 对 Rust 评估的意义/限制 |
|---|---|---|
| 2.4.0 静止 2560×1600@120：p50 15ms / p90 21ms；高动态：p50 20–22 / p90 25–27；`codec_ms` 约一个帧间隔（120fps 10–12ms、1080p 7–9ms、90fps 17–18ms） | `开发日志.md:5087-5185`；单机 20s，旧口径 | 最接近现代口径的历史锚点；必须同环境重测；不能直接作为验收线 |
| 2.1.1 40min 扩展屏 2560×1700：p50 约 15.6→15.0→15.6，p90 20–21，事件 0；20min 镜像 15.2→14.6→14.0 | `开发日志.md:4699-4800`；手动长跑 | 长稳设计模板；需自动化重跑 |
| 原生 vs ddagrab（2.0.0）：启动 1.37s vs 3.65s；p99 18.9 vs 31.3ms；端到端 p50 均约 13ms，p90 原生 19–37 vs ddagrab 19–47，max 43–56 vs 47–156 | `开发日志.md:4398-4427`；C++ vs ffmpeg | 说明采集器差异；**不是 Rust 成绩** |
| 链路实测：充电线 13.7 Mbps；普通线 154.2/147.3 Mbps；快口 597 Mbps；1080p60 满屏运动 Q=20 约 2.3–2.7 Mbps | `README.md:309-324` | 每轮必须重测链路；线材/端口是强变量 |
| 编码预设/画质：H.264 P1/P4/P5 编码 2.23/3.88/6.54ms p50；HEVC P1/P4/P5 2.10/4.42/4.41ms p50；CQ17/20/26 码率等 | `开发日志.md:4608-4623,4648-4676` | 只作 sanity check；与 GPU/驱动强相关 |
| 触摸隧道/Injector：逐条 write 到达 22/600（31.4ms 间隔），600 条一次写到达 600/600；Injector.move 2000 次 p50 0.457ms、p99 1.069ms | `开发日志.md:1339-1370`；旧版/单次 | 只说明隧道与注入微基准；不是触摸→显示端到端 |

### 10.2 测试环境记录（每轮必须落盘 `env.json`/CSV）

- **主机**：型号、CPU、内存、OS build、电源计划、游戏模式、后台主要进程、主屏分辨率/刷新率/缩放/HDR、系统时间/时区。
- **GPU**：dGPU/iGPU 型号、驱动版本、NVENC 支持、显存、温度、功耗、驱动电源管理。
- **VDD/显示**：驱动版本、`vdd_settings.xml` 哈希/模式表、虚拟屏分辨率/刷新率/位置/主副/扩展模式/DPI；第三方虚拟适配器列表。
- **手机**：型号、序列号、Android build/fingerprint、面板分辨率/刷新率、省电/温控/电池温度、是否充电、后台、刷新率设置。
- **链路**：USB 口类型（USB2/3/直连/Hub/延长线）、线材、adb 版本、投屏前后 `linkspeed` 实测 Mbps。
- **软件/二进制**：DroidExtend 版本/exe sha256、APK versionCode+sha256、ffmpeg 版本/构建、DroidCapture.exe sha256、NVENC 驱动/头版本、git commit、Rust 工具链/编译 profile（release/LTO/panic）。
- **场景**：测试图案/程序参数、静态/动态、光标/触摸开关、屏幕内容、有效新内容帧率。
- **运行**：日期/顺序、每轮起止、预热区间、异常事件（clock fix/behind/resync/skip/dropped）、温度/后台、无效轮原因。

### 10.3 计时链与测量点补全

```
[采集 t_acq] → [转换/编码 t_enc_done] → [主机 reader t_stamp] → [socket 写完成 t_send]
    → [adb/USB → 手机 recv t_recv] → [入解码队列 t_hand] → [输出/交 Surface t_release]
    → [SurfaceFlinger/合成/vsync → 真正 present t_present] → [用户看到]
```

| 段 | 现状 | 目标改进 |
|---|---|---|
| 采集→编码 | native 有 `t_acq`/`t_out`/`enc_ms`，但 stderr `perf` 被主机丢弃；ffmpeg 无逐帧采集戳 | native 输出结构化 `perf`（JSONL）；Rust 逐 AU 传 `t_acq/t_enc_done`；ffmpeg 用 PTS/调试时间戳或单独微基准 |
| 主机打戳 | reader `os.read` 后统一打戳，同 chunk 共戳 | 按 AU 边界记录独立时间；协议和上报能拆出 `t_enc_done→t_stamp→t_send` |
| 发送 | 无发送完成时间；`send_ms` 在 server.stats 但未上报/记录 | 记录 `t_send`/socket 队列；host 日志按真实 socket 字节计 Mbps |
| 接收/解码 | 手机 perf 只有 2s 窗口 + 每 10s 一行；`latency_p50/p90` 是 256 帧环 | 调试构建逐帧 JSONL：`t_recv/t_hand/t_deq/t_release`；保留旧汇总格式 |
| 真正上屏 | 无；`releaseOutputBuffer` 前取 now | SurfaceFlinger `--latency`/`--timestats` 或 perfetto FrameTimeline；先确认 SurfaceView 层覆盖；用 240/480fps 相机交叉校准 |
| 资源 | 无 | `nvidia-smi`/NVML 1Hz；`Get-Counter`/`Get-Process` 采进程树 CPU/RSS；`dumpsys` 采手机可选 |

**新口径定义**（建议冻结为 `host_to_present`）：`t_present - t_acq`（或 `t_present - t_stamp`，两者都记）；旧口径继续保留用于与历史/旧版连续对比。**禁止用旧口径数字冒充真正上屏延迟。**

### 10.4 对比组、配置与公平性

**对比组**（一次只变一个因素）：

| 组 | 主机层 | 采集/编码后端 | APK | 用途 |
|---|---|---|---|---|
| `P-native` | 当前 Python 2.4.9 | C++ DroidCapture（auto 默认） | 同一 APK | **Rust 主机层重写的主对照** |
| `R-host` | 新 Rust 主机 | 同一 C++ DroidCapture | 同一 APK | 隔离主机编排/协议/发送收益 |
| `P-ffmpeg` | 当前 Python | ffmpeg ddagrab | 同一 APK | 旧路径/采集编码对照 |
| `R-full` | Rust 主机 | Rust 采集编码（若阶段 5 决定实现） | 同一 APK | 单独验证采集器收益；需微基准，不混入 R-host 结论 |
| `A/A` | 任一固定版本重复 | 同左 | 同一 APK | 求噪声底 |

**固定配置/变量矩阵**（主基线建议，实施前确认）：

- 主基线：扩展屏 2560×1600@120 位于主屏右侧；目标 120fps；`h264_nvenc`；VBR CQ20、上限 40Mbps；preset P1；无限 GOP + 按需 IDR（2.4.0 语义）；单帧 VBV=码率/帧率×4；`zeroReorderDelay=1`、`enableLookahead=0`；`draw_mouse=False`（视频基准）；触摸关闭；同 APK；同线材/端口；冷启动后等 10s、预热 5s 丢弃。
- 变量（一次一个）：显示拓扑（扩展/镜像）、分辨率/刷新率（1080p60、2560×1600@120、2560×1600@90、3200×2136@120）、场景（静止/全屏动画/高动态/1080p60）、编码器（H.264/HEVC）、码控/码率（VBR CQ20/上限40、CBR20、CBR60、Q17/Q26）、preset（P1/P4/P5/P7）、GOP（无限+IDR / 1s）、后端（native/ddagrab/gdigrab/Rust）、指针/触摸开关、APK 版本。
- **必须记录实际生效值**（不要只记录 UI 表单或 `DEFAULTS`）；历史 `latency.py` 自己覆盖了分辨率和参数（1920×1080@60、40Mbps、Q20、gop120、p4、draw_mouse=False，见 `[latency.py:27-65](</D:/dsh projects/droid-extend/tools/latency.py#L27-L65>)`），与 `DEFAULTS` 不同，基准 runner 不能用默认值冒充。

**公平性硬约束**：

1. 同一机器/GPU/驱动/OS build/电源计划/VDD 版本/模式表/显示拓扑；记录 `backend_used`（[session.py:1157](</D:/dsh projects/droid-extend/host/session.py#L1157>) 有日志）。
2. 同一线材/同一 USB 口；每轮前后 `linkspeed`，变化 >20% 或低于 2×码率上限（40Mbps→建议 ≥80Mbps）则无效。
3. 同一手机/APK（versionCode+sha256）/Android build/刷新率/省电/温控；后台清理，统一充电状态与轮间空闲。
4. 同一实际生效编码参数/场景/日志级别/构建类型（release、LTO、无调试器、二进制哈希固定）。
5. 同一测量点与聚合脚本；A/B 都采逐帧原始数据；不得用旧 logcat 口径对比新 present 口径，不得用不同窗口/版本的分位数混比。
6. 轮次顺序平衡（ABBA/随机化），同日完成；A/A 先求噪声底；一次只改一个因素。
7. 无效轮补跑而非挑最好；所有原始数据（含无效轮及原因）保留。

### 10.5 轮数、预热、分位数与判定规则

- **A/A 噪声底**：同一版本 5–10 轮，计算每轮 p50/p90 的 run-to-run SD、CV、极差；`MDE ≈ max(2×SD, 1ms)` 作为最小可检测效应（历史已有 1–2ms 属噪声的先例，见 `开发日志.md:4625-4647`）。
- **轮次**：每配置 ≥5 有效轮 × 20s（120fps 约 2400 帧）；长稳 40min 至少 1–2 次；启动/停止 n≥10 次冷启动；每轮丢首 5s 预热，并剔除含 `clock fix/behind/skipping/resync` 的窗口。
- **分位数**：每轮 p50/p90/p99/max；报告合并样本分位与轮级中位数 [IQR]；注明 p50 环窗口（256 帧）与整轮分位含义不同；分位算法与 App 对齐（`round((n-1)*p/100)`）并给 nearest-rank 复核。
- **均值/中位差**：配对比较（同轮/同日），bootstrap 95% CI（10k 重采样）+ Wilcoxon 符号秩/Mann-Whitney U；报告 Hodges-Lehmann 中位差/效应量；CI 排除 0 且超过 MDE 才谈回归。
- **无效规则**：`clock fix/behind/skipping/resync`（预热后）、手机 `dropped_out`/`skipped` 超基线、链路不达标、GPU 过温降频、后台大负载、样本数不足、显示模式/APK/exe 哈希不符、环境记录缺失 → 无效并补跑。
- **禁止**：只报最好值；拿 2.0.0 幸存样本与 2.1.0 全样本对比；把旧口径与新 present 口径混比；把主机节流日志某一行当整轮结果。

### 10.6 指标、工具与建议通过标准（S1 后冻结）

| 指标 | 现状/工具 | 采集方式 | 建议通过标准（基线复测后冻结） |
|---|---|---|---|
| 采集 FPS | capture stats / 逐 AU | 20s 窗口；`frames` 差分 + monotonic 时间戳 | 120 目标时 119–121；Rust ≥ Python −0.5%；无连续 2s <115 |
| 接收/显示 FPS | 手机 `perf`/逐帧 | `DXU1` + 新 JSONL；`renderedFrames` 差分 | ≥目标 −1fps；Rust 不低于 Python −1fps；`shown≈recv` |
| 有效新内容帧占比 `fresh_ratio` | 现状无（native repeats 被丢弃） | 图案计数/哈希或 native repeats；逐帧 fresh 标记 | ≥Python 基线 −2pp；能产 120 新内容/秒时目标 ≥95%；禁止“FPS 满但 fresh 崩” |
| 旧口径延迟 p50/p90/p99/max | 手机 perf/逐帧 | 20s×≥5；去预热；合并样本 | Rust 非劣：p50 ≤ Python+1ms、p90 ≤+2ms、p99 ≤+3ms；绝对锚点待 S1 复测（历史 2.4.0 静止 p50 15/p90 21、动态 20–22/25–27 仅参考） |
| 拆分 `net/iq/codec/dec` | perf/逐帧 | 各段 p50/p90；注意各窗中位数不能严格相加 | 各段 p50 不劣于 Python+1ms；`iq` 不升；`codec` 不高于基线+2ms；`net` 同链路应≈相同 |
| 真切上屏延迟 | 现状无；需 SurfaceFlinger/FrameTimeline/相机 | 校准后抽测；与旧口径并列 | 同口径下 Rust ≤ Python+2ms p50/+3ms p90；无法取得时标“未验证” |
| 采集/编码微基准 | native `perf` 被丢弃；bench_capture 仅测吞吐 | 独立跑 DroidCapture/ffmpeg；解析 enc/acq_gap/repeats/dropped；`--verbose` | 启动时间、编码 p50/p90、采集间隔、GPU/CPU、重复/丢帧与基线对照；无回归 |
| 主机 CPU | 现状无 | `Get-Counter`/`Get-Process` 1Hz 进程树+系统 | 稳态 ≤Python 基线（目标降 ≥20% 若替换编排）；不劣于 +5pp；背景一致 |
| GPU/NVENC/显存/温度 | 无 | `nvidia-smi`/NVML + GPU Engine 1Hz；空载/推流分开 | 推流态不劣于 Python +5pp；不触发降频；记录空载 VDD 合成基线 |
| 主机内存/RSS | 无 | `Get-Process`/`Get-Counter` 1Hz；稳态 10s 均值+峰值；40min 趋势 | 稳态 ≤Python+10%（或+50MB，取宽者并冻结）；40min 非单调泄漏（建议 ≤20MB） |
| 启动/停止 | `exe_e2e.py` 仅打印 `startup took` | 冷启动 n≥10：进程启动→窗口可交互；开始→首帧采集；开始→手机首帧；停止→退出/焦点恢复 | 不劣于 Python +0.2s（或冻结阈值）；**Rust 应消除 `sleep(1.2)`+轮询 HWND**；无残留进程/端口/虚拟屏 |
| 丢帧/跳过/事件 | 手机 perf + 日志 | 每轮计数，分母明确 | 预热后 0 次 `behind/skipping/resync/clock fix`；`dropped_out` ≤Python 且 ≤0.5%；主机 dropped/repeats 不劣 |
| 40min 稳定 | 历史手动 | 15 分钟窗统计 p50 漂移/p90/fps/内存/事件 | p50 漂移 ≤2ms；p90 ≤基线+2ms；FPS 保持；无泄漏/热降频；0 异常事件 |
| 触摸回传 | `tunnel_bench.py` + 新埋点 | 批量 5400B 与逐条 9B；真实 120Hz 指针；可选相机 | 600/600 无丢失；到达/注入 p50/p90 不劣于 Python+1ms；触摸→显示不劣于 +5ms（同路径）；无 >50ms 尖峰 |
| 链路 | `linkspeed.measure` | 每轮前后（停流） | 前后差 ≤10%；≥2×码率上限；低于 40Mbps 判环境不达标 |
| 稳定性/合规 | runner | env/哈希/样本数/异常清单/无效轮 | 环境完整、≥5 有效轮、原始数据归档、A/A 已算；否则标“无效/待补” |

### 10.7 工具与落地步骤

- **现有可用**：`linkspeed.py`（生产链路测速）、`capture.py` 统计、手机 `perf` 日志、`tools/bench_capture.py`/`readlat.py`/`bench_shot.py`（采集/读取微基准）、`tools/tmp/latency_clock_test.py`（时钟逻辑回归）、`tools/tmp/encoder_matrix.py`（编码器可用性）、`tools/tmp/tunnel_bench.py`（触摸隧道）、`tools/exe_e2e.py`（启动/功能冒烟，非性能）。
- **需新增（先列计划，尚未创建）**：
  1. `bench runner`：固定配置 → 起流 → 采逐帧 JSONL/主机日志/logcat/GPU/CPU/链路 → 多轮 → A/A/CI → 报告；先修 `latency.py` 的过期过滤/解析（或直接由 runner 取代）。
  2. 环境采集脚本：`env.json` + 二进制/APK 哈希 + VDD 模式表 + 链路。
  3. Android 调试输出（逐帧时间戳；不改变正式行为）；native 结构化 `perf` 解析/输出（不改/或独立 verbose 模式）。
  4. 真 present 采集（SurfaceFlinger/FrameTimeline 先验证；相机校准可选）。
- **落地顺序**：
  - **P0（先做）**：runner + 环境/哈希/链路 + 旧口径逐帧/2s 数据 + A/A 噪声底 + 20s×5 静态/动态基线；解析 native `perf`；冻结旧版基线。
  - **P1**：CPU/GPU/RSS 1Hz；真 present 校准；40min 长稳；冷启动/停止；触摸时间戳；fresh_ratio。
  - **P2（可选）**：240/480fps 相机 gold；PresentMon/ETW/GPUView；手机功耗/温度。
  - **验收冻结**：用 S1 复测的 Python 基线重写全部绝对阈值，之后才开始 Rust A/B。
- **报告模板**（每轮/每阶段）：结论（PASS/FAIL/INCONCLUSIVE + MDE/效应量/CI）→ 环境（env.json、哈希、链路、无效轮）→ 测试矩阵与实际生效 cfg → 结果表（P-native/R-host/P-ffmpeg/R-full，指标中位数 [IQR]、合并分位、差值 [CI]）→ 延迟拆分与尾部/异常事件 → 原始数据清单/哈希 → 偏差/限制/未验证项。**所有数字必须可回溯到原始样本；不得编造。**

---

## 11. 未确认事项与需要你回答的问题

> 我给出推荐默认值，便于你快速确认；标 **“阶段 0 前”** 的需要在开工前定，标后续阶段的可晚点定。

### A. 阶段 0/1 前必须确认

1. **Rust 工具链与 CI**：本机没有 rustup/rustc/cargo；已有 MSVC 2022（`D:\msvc2022`），没有 `g++/gcc`。是否同意安装 Rust stable 工具链并采用 **MSVC（推荐，避免额外装 MinGW）**？是否同意在 GitHub Actions 增加 Windows 构建/测试 job？
   *推荐默认：rustup + MSVC + windows-rs/webview2-com；CI 在阶段 1 加 fmt/clippy/test，阶段 9 加完整构建。*
2. **`DroidCapture.exe` 处理方式**：源码缺 `nvEncodeAPI.h` 和构建脚本，无法复现编译。是否同意**阶段 10 前把现有 C++ `DroidCapture.exe` 作为冻结 sidecar 保留**，Rust 只做进程编排/时间戳/背压/降级；Rust DDA/NVENC 采集器仅作为阶段 5 之后的独立实验？如果希望重写采集器，需要你提供可编译的头文件/构建方式（或授权我阶段 5 重新搭建）。
   *推荐默认：先冻结 sidecar；阶段 5 用基线数据决定是否重写采集器。*
3. **Rust 迁移范围确认**：是否确认 §1.1 的范围——Windows 主机端核心最终全 Rust、最终移除 Python 运行时/开发工具；Android Java、VDD 驱动、FFmpeg/NVENC、Inno Setup、HTML/CSS/JS 保留；PS/bat 驱动脚本保留？
   *推荐默认：按上确认；这是你此前已表达的方向，请最终确认一次作为阶段 0 基线。*
4. **标题栏/GUI 方案**：当前是“GDI 标题栏 + WebView2 region 挖洞 + HTML 右侧按钮”的混合实现，源码命中路径存在漂移，且不处理 `WM_DPICHANGED`。阶段 7 你接受哪种方案？① 先运行时验证，若 hybrid 稳定则用 `webview2-com` 像素级保留；② 改为**全 HTML 标题栏 + 系统拖动**（简化/DPI 更稳，但观感略变）；③ 原生 DWM 标题栏（最稳但风格变化更大）。
   *推荐默认：阶段 0 先运行时验证 hybrid 命中；若确认脆弱，优先 ② 全 HTML 标题栏（需你确认 UI 观感）；不建议盲目复刻死分支。*
5. **更新安全方案**：你是否有/愿意购买 Windows 代码签名证书（Authenticode）？若没有，是否接受 **内嵌公钥 + 对安装包/发布元数据做 detached 签名（如 Ed25519/minisign）**，由新客户端校验后再执行；旧 2.4.9 客户端因无验签能力，只能靠 SHA-256 + HTTPS 兼容过渡。
   *推荐默认：阶段 9 实现内嵌签名校验；有证书则叠加 Authenticode；没有证书时至少做 detached signature + 安装结果回执/失败回滚，并更新 README 安全声明。*
6. **管理员权限与本地端口安全（H6）**：当前整个程序以管理员运行，27184 无认证。是否同意：① 短期在触摸协议加入兼容握手/每会话 token（Android 需配套更新，旧 APK 仍兼容接入或提示更新）；② 长期评估把 VDD/更新等提权操作拆到最小 helper，主程序降权？拆分会影响更新/驱动架构，需你决策。
   *推荐默认：阶段 0 记录 ADR；阶段 6/8 先加兼容认证；阶段 9 再评估拆 helper（不阻塞核心迁移）。*
7. **卸载/迁移数据策略（H7）**：是否同意：① 新入口恢复旧布局迁移（`~/.droidextend`、`data_dir.txt`、旧 TEMP 清理）；② 卸载默认保留/提示保留用户设置与日志（或至少二次确认），**绝不删除 `github.token`**；③ 卸载清理开机任务/HKCU Run；④ 自定义 `update_dir` 提示/清理？还是保持“卸载删除全部应用数据”的现有行为？
   *推荐默认：迁移恢复；卸载弹窗明确选项（保留/删除设置，默认保留）；绝不删 token；清理自启；自定义 update_dir 提示手动清理。*
8. **性能验收阈值**：是否接受 §10.6 的“**非劣 + 冻结阈值**”原则：先在阶段 0 复测 Python 基线并冻结绝对阈值，Rust 对比要求 p50 ≤ +1ms、p90 ≤ +2ms、FPS/丢帧/CPU/RSS 不劣（超过 A/A 噪声底才算回归）；性能目标只作为测量结果，不做预先承诺？
   *推荐默认：接受；阶段 0 出基线后把具体阈值写入验收清单。*
9. **是否把本审计报告写入仓库**：目前按“不得修改文件”只在对话中交付。阶段 0 时是否要把中文报告及英文版（AGENTS 要求新文档双语）写入 `docs/` 或仓库根？
   *推荐默认：阶段 0 开始后写入 `docs/Rust迁移深度审计报告.md` + `docs/RUST_AUDIT.en.md`（或你指定的文件名），并按 AGENTS 规则更新索引/README。*

### B. 后续阶段前确认

10. **测试设备与权限**：阶段 0/4/6 需要真机：当前小米平板 `d1de99c4`、带 GameViewer 10 个虚拟屏与 VDD 的本机是否可用？是否允许在专用测试时段切换显示模式、安装/卸载 VDD 驱动、adb reverse、重启机器/应用（由我执行或你配合点击 UAC）？是否有第二台带 MuMu/Parsec 等第三方虚拟屏的机器用于 H1 回归？
    *推荐默认：用现有小米平板 + 本机；测试前备份设置并记录 VDD 状态；涉及驱动/重启的操作先汇报再执行。*
11. **预发布语义**：修复 `ver_key` 忽略 beta 计数、`newer` 对同号预发布双向为 True 的问题后，`check_prerelease` 的预期是：① 包含稳定版，预发布按数字排序（推荐）；还是 ② 只查预发布、完全排除正式版？是否允许同一版本号下存在多个 beta（beta1/beta2）？
    *推荐默认：保留“包含稳定版 + 正确排序预发布计数”，支持同号多 beta；当前列表 20 条上限可保留但需验证。*
12. **Android 改动边界**：阶段 8 是否同意“默认不改 Java，只做最低必要改动”？如果需要，以下哪些可以接受：① 触摸认证握手/token；② 滚动单位归一化；③ 前台服务/常驻通知以改善后台保活；④ targetSdk 升级。
    *推荐默认：默认不改；①②仅在安全/协议验收认为必须时做并保持旧 APK 兼容；③④单独立项，不混入 Rust 迁移。*
13. **Windows/WebView2 支持范围**：目标是否仍为 Windows 10/11 x64 + 系统自带 WebView2？是否需要 ARM64、Win7/8、无 WebView2 环境支持？这影响 Win32 API 选择、WebView2 固定运行时与安装包体积。
    *推荐默认：Windows 10 2004+/11 x64，要求 WebView2 Runtime（缺失时提示并引导安装）；不做 ARM64/Win7。*
14. **迁移期旧版修复策略**：审计发现的 H1–H8 中，是否允许我在阶段 0/迁移期先修其中“会让基线或旧版不可靠”的少量阻塞项（例如 `ROOT\DISPLAY\0001`、`_ask_install` 超时语义、NOTICE 类型/运行中触摸开关），还是旧 Python 完全冻结、只在 Rust 对应阶段修？
    *推荐默认：旧版只修阻塞基线和数据安全的极小改动（每项先汇报），其余在 Rust 对应阶段修复；保持旧版作为稳定 oracle。*

---

## 12. 本次是否修改文件，以及只读验证记录

**本次没有修改、删除、重命名或生成任何仓库文件，也没有修改 DSH 配置、驱动或系统设置。**
工作区最终状态：`git status --short` 为空；`HEAD = 5bcd20d`。根 `updates/` 目录当前为空；`DroidExtend-光标诊断.zip` 为已跟踪文件。

**实际执行过的只读验证**：

| 操作 | 结果 |
|---|---|
| 源码/文档/配置/脚本读取、grep、目录枚举 | 覆盖 `host/`、`android/`、`tools/`、`tests/`、`.github/workflows/ci.yml`、README/CHANGELOG/AGENTS、原方案与补充提示词；未运行会改动显示/设备/系统的脚本 |
| `python -B -m unittest discover -s tests -t . -v` | **Ran 28 tests in 0.574s, OK**；`-B` 禁止写 `.pyc`，不修改文件 |
| `Get-AuthenticodeSignature DroidExtend.exe / dist\DroidExtend-Setup-2.4.9.exe` | 两者均 **NotSigned** |
| `git status --short` / `git log -1` / `git branch -a` / `git tag` / `git ls-files` | `main` 分支、`HEAD 5bcd20d`、最新 tag `v2.4.9`、工作区干净；仅 `main` 与 `origin/main` |
| 工具链/环境检查 | `python 3.14.7`；`pyinstaller 6.22.3`、`pythonnet 3.2.1`、`pywebview 6.2.1`；WebView2 `158.0.4370.61`；Inno Setup 6 存在；MSVC 2022 位于 `D:\msvc2022`；**无 rustc/cargo/rustup、无 g++/gcc** |
| 构建/安装/设备 E2E | **未运行**：没有构建 APK/exe/安装包；没有启动 DroidExtend；没有执行安装器、驱动脚本、更新、adb reverse、投屏或修改显示模式；没有连接手机 |

**说明**：子代理的审计也都是只读操作；本报告没有把推断/历史数据当作实测结果，所有需要真机确认的项目都标了 `[需实机验证]`。如果你确认本报告与 §11 的选择，我再进入阶段 0（基线与冻结），并继续按“每个阶段汇报、真机实测、等你验收”的方式推进。
