<p align="center">
  <a href="assets/intro-zh.svg"><img src="assets/intro-zh@2x.png" alt="DroidExtend —— 用一根 USB 数据线，把安卓手机变成 Windows 的第二块显示器" width="100%"></a>
</p>

<p align="center">
  <b>简体中文</b> · <a href="README.en.md">English</a>
</p>

<p align="center">
  <a href="https://github.com/Blank2007/DroidExtend/actions/workflows/ci.yml"><img src="https://github.com/Blank2007/DroidExtend/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MITNC--1.0-red.svg" alt="License: MITNC-1.0"></a>
  <img src="https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011-0078D6.svg" alt="Platform: Windows 10 / 11">
  <img src="https://img.shields.io/badge/Platform-Android%205.0%2B-3DDC84.svg" alt="Platform: Android 5.0+">
  <a href="https://github.com/Blank2007/DroidExtend/releases/latest"><img src="https://img.shields.io/github/v/release/Blank2007/DroidExtend" alt="最新版本"></a>
</p>

# DroidExtend — 用数据线把安卓手机变成 Windows 的拓展屏

一根 USB 数据线，手机立刻变成电脑的第二块显示器：**不是投屏镜像，是真的扩展桌面**——
你可以把窗口从笔记本屏幕拖到手机上，鼠标直接在上面操作。

* 画质、帧率、分辨率、刷新率、码率**全部可调**
* 走 USB 数据线（adb），**不依赖 Wi-Fi、不需要同网段、不装任何第三方 App**
* 电脑端：Rust 原生程序（`rust/` 下的 `dx-app` / `dx-shell` 等 crate；3.0.0 起默认宿主，不再需要 Python；3.0.1 起构建与发版也迁入 Rust 的 `xtask`，仓库不再含 Python 开发工具；3.0.2 修复 2.4.9 旧版程序内更新安装时报「您必须输入一个带驱动器盘符的完整路径」的问题；3.1.0 起程序启动时只请求一次管理员权限，之后整个会话不再弹 UAC，后台命令不再出现 PowerShell / cmd 控制台窗口，日志默认与 2.x 一样简洁并可在设置里勾选「完整日志」；3.2.0 补齐程序内更新（检查更新 / 下载并安装）、数据线测速、光标绘制检测与 USB 驱动安装，行为对齐 2.4.9；3.2.1 修复窗口 / 任务栏 / 托盘与 exe 文件图标（内嵌 ICO + 运行时加载）、最小化到托盘后点快捷方式无法重新打开（命名事件唤醒主实例，不触发 UAC），安装目录在检测到旧版本时沿用「应用和功能」记录的旧位置并刷新桌面快捷方式），界面由系统自带的 WebView2 渲染（2.4.2 起）；采集走自带的原生采集器（桌面复制 → NVENC 硬件编码，不经过 ffmpeg），没有 NVIDIA 卡时自动用 ffmpeg 的 ddagrab；3.2.2 修复「退出时彻底关闭虚拟屏」跨重启后自动投屏 / 启用虚拟屏失败的问题（3.1.0–3.2.1 把驱动设备节点的开关 / 重启改为纯 `pnputil` 的回归：跨重启被禁用的节点上 `pnputil /enable-device` 返回退出码 1167；3.2.2 在 `pnputil` 失败时回退到隐藏窗口的 PowerShell `Enable-PnpDevice` / `Disable-PnpDevice`，并按 OEM 代码页解码驱动输出、显示完整的驱动失败原因），无需改设置；3.3.0 恢复主界面四项实时指标（采集 fps / 发送 Mbps / 手机 fps / 上屏 ms）与「采集显卡」显示（并跟随设置里所选的采集显卡），设置→设备里新增「采集显卡」下拉可切换采集卡（AMD 核显 + AMF 编码也直接由 ddagrab 采集，不再回退 gdigrab），触摸关闭时不再保留 `tcp:27184` 隧道（点手机画面不再卡约 1 秒），Android 端新增「断开连接或停止投屏后 5 秒自动退出」开关（默认开），并说明 NVIDIA 控制面板为何看不到虚拟屏
* 手机端：随包附带的 `dist/DroidExtend.apk`

---

> ### 🤖 这个仓库的代码是 AI 写的
>
> **全部源代码由 AI 编码代理编写**——在 **DeepSeek Harness** 里、用 **deepseek-flash** 模型，
> 于 2026-10-10 至 2026-10-16 的几次会话内从零写完，此后每个版本都由它在同一个仓库里继续维护。
> 人类（[@Blank2007](https://github.com/Blank2007)）负责提需求、插上真机、在需要管理员权限时点“是”、以及验收。
>
> 整个过程（包括踩过的每一个坑和实测数据）记在 **[开发日志.md](开发日志.md)** 里，
> 里面有两个我觉得挺值得一读的 bug：**一行 `p.stdout.read()` 造成的 100 ms 延迟**，
> 以及**一个只有换目录才能复现、最后发现是 AI 会话沙箱在拦的显示配置问题**。

**它有什么特别的**

| | |
|---|---|
| 🖥️ **真扩展桌面** | 不是镜像投屏。`Win+P` 里会多出一块显示器，窗口能拖过去，鼠标能直接在上面点 |
| 🔌 **纯 USB** | 走 `adb reverse` 隧道，不依赖 Wi-Fi、不用同网段、手机端不装任何第三方 App |
| ⚡ **低延迟** | 实测 **15 ms 上屏**（2.0.0 起的新口径：主机发出 → 真的出现在屏幕上；2.1.1 实测 p50 15 ms / p90 18–20 ms，其中传输 0–2 ms、解码与呈现 11–18 ms，连跑 6 分钟不爬升） |
| 👆 **能反控** | 手机上的点按 / 双击 / 拖动 / 长按 0.5 秒=右键 / 双指滚动，直接注入到 Windows |
| 🧹 **停止即消失** | 点「停止」或直接退出程序，虚拟屏立刻从系统里摘掉，不留幽灵显示器；只拔线没点停止时，屏会先留在系统里，重连后点一次停止就收回 |
| 🎛️ **全硬件链路** | 原生采集(零拷贝桌面复制) → `h264_nvenc`(GPU 编码) → `MediaCodec`(手机硬解)，采集编码几乎不吃 CPU；没有 NVIDIA 卡时自动回落 ffmpeg `ddagrab` |
| 📦 **开箱即用** | 约 28 MB 的安装包（3.0.0 起不含 Python 运行时与 `_internal\`），ffmpeg / adb / 驱动 / APK 全在里面，装完不用再准备任何东西 |
| 🔄 **校验过的更新包** | 3.2.0 起程序内更新已可用：关于页的「检查更新」查询 GitHub Releases（同页勾「测试版也算上」可把预发布一起看），有新版本时弹窗列出更新说明，可「打开下载页」或「下载并安装」；更新包必须通过校验（大小 / SHA256 / 文件格式，**校验不过就不装**），通过后静默安装并自动重启（全程无窗口）。程序启动约 3 秒后还会按设置自动检查一次（默认开，条款接受后生效），发现新版本发托盘通知，未在投屏时每个版本只弹一次窗。3.2.0 之前的版本（含 3.0.2 / 3.1.0）没有更新入口，需要手动装一次新版安装包 |
| 🪟 **图标与托盘唤醒** | 3.2.1 起程序自带 `DroidExtend` 图标资源：窗口标题栏、任务栏、托盘、托盘溢出弹窗与 exe 文件本身都是 **D** 图标（优先读 exe 同目录的 `DroidExtend.ico`，没有就用内嵌的那份）。最小化到托盘后再点开始菜单 / 桌面快捷方式，会通过命名事件 `Local\DroidExtend.Activate` 唤醒已有窗口（主实例以管理员运行时也不弹 UAC、不再被 UIPI 拦截而静默失败）；升级安装时桌面快捷方式默认勾选并刷新为带 `gui` 参数 |
| 🖥️ **跨重启虚拟屏恢复** | 3.2.2 修复「退出时彻底关闭虚拟屏」（默认）跨重启后自动投屏 / 启用失败：3.1.0–3.2.1 去 PowerShell 窗口时把驱动设备节点的开关 / 重启改成纯 `pnputil`，跨重启被禁用的节点（Problem 22）上 `pnputil /enable-device` 返回退出码 1167「设备没有连接」；3.2.2 在 `pnputil` 失败（且不是用户取消 UAC）时回退到隐藏窗口（`CREATE_NO_WINDOW`）的 PowerShell `Enable-PnpDevice` / `Disable-PnpDevice -Confirm:$false` 并校验状态，同时按 OEM 代码页解码 `pnputil` 输出、把驱动失败的完整原因写进日志和界面提示（不再只剩乱码的「Microsoft PnP 工具」标题行或泛泛的「设备节点存在，但屏幕未激活」）；设置无需改动 |
| 🎛️ **实时指标与采集显卡** | 3.3.0 起主界面状态行四项实时指标（采集 fps / 发送 Mbps / 手机 fps / 上屏 ms）与下方细节行的「采集显卡」恢复实时显示（3.2.x 曾因未接线一直显示 `-` / 空白）；`≡ → 设置 → 设备` 里新增「采集显卡」下拉（自动（推荐）或指定某张显卡），下次开始投屏生效；关闭「手机触摸控制电脑」时不再保留触摸用的 `tcp:27184` 隧道，点手机画面不会再让视频卡约 1 秒；AMD 核显 + AMF 编码（`h264_amf` / `hevc_amf`）也直接走 ddagrab 采集（同卡 / 跨卡自动绑定设备，不再回退 gdigrab）；主界面采集显卡跟随设置选择；手机端「显示设置」新增「断开连接或停止投屏后 5 秒自动退出」开关（默认开，从未连接成功不触发） |

> **想直接拿现成的？**
> * 安装程序 ⬇️ **[最新版本](https://github.com/Blank2007/DroidExtend/releases/latest)**（文件名形如 `DroidExtend-Setup-3.3.0.exe`，约 28 MB）
> * 手机端 App ⬇️ **[DroidExtend.apk](https://github.com/Blank2007/DroidExtend/releases/latest/download/DroidExtend.apk)**（约 160 KB）
> * 想留在旧版或需要回退：2.4.9（Python + pywebview 宿主，可回退的旧稳定版）的安装包仍保留在 [v2.4.9](https://github.com/Blank2007/DroidExtend/releases/tag/v2.4.9)（`DroidExtend-Setup-2.4.9.exe`，约 41 MB）
>
> 也可以在 [Releases](https://github.com/Blank2007/DroidExtend/releases) 页面里下载。
> 注意安装包的**文件名带版本号**，所以这里给的是 releases 页面链接而不是直链。
> 本仓库只放源码 —— 二进制依赖（ffmpeg、adb、Android SDK、虚拟显示驱动）加起来约 350 MB，没有进仓库。

## 各版本改了什么

放在 **[开发日志.md](开发日志.md)** 里（英文版：**[CHANGELOG.en.md](CHANGELOG.en.md)**），
一版一节，附带当时的实测数据和踩过的坑。这里只讲怎么用。

Rust 重写按阶段推进。阶段 0（基线与准入冻结）的验收报告见 [阶段0验收报告.md](docs/阶段0验收报告.md)；该阶段的云端备份发布为 [v3.0.0-beta.1](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.1)（预发布，行为等同 2.4.9，不含 Rust 替换实现）。阶段 1（Rust workspace 与应用骨架）已验收（2026-12-15），验收报告见 [阶段1-工作区与应用骨架.md](docs/阶段1-工作区与应用骨架.md)，云端备份发布为 [v3.0.0-beta.2](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.2)（预发布，行为等同 2.4.9，不含阶段 2 实现）。阶段 2（ADB 与 Android 设备管理）已验收（2026-12-16），验收报告见 [阶段2-ADB与Android设备管理.md](docs/阶段2-ADB与Android设备管理.md)，云端备份发布为 [v3.0.0-beta.3](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.3)（预发布，行为等同 2.4.9，不含后续阶段实现）。每阶段验收后的 beta 预发布由 `tools/auto_release.py`（阶段 11 起为 `cargo xtask auto-release`，旧脚本已移除）自动完成（正文顶部固定三行 beta 警告），稳定版以 2.4.9 为准（3.0.0 起为 Rust GUI 宿主）。阶段 3（协议与会话管理）已完成实现与真机验证，并按用户指示于 2026-12-17 自动发布预发布 [v3.0.0-beta.4](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.4)（行为等同 2.4.9，不含后续阶段实现，待验收；`Rust CI` run `49840877062` success）；验收报告见 [阶段3-协议与会话.md](docs/阶段3-协议与会话.md)。阶段 4（显示控制：`dx-display` 与 `display` CLI）已完成实现、独立验证与真机验证（2026-12-18），并按用户指示自动发布预发布 [v3.0.0-beta.5](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.5)（行为等同 2.4.9，不含后续阶段实现，待验收）；验收报告见 [阶段4-显示控制.md](docs/阶段4-显示控制.md)（英文：[STAGE4_DISPLAY_CONTROL.en.md](docs/STAGE4_DISPLAY_CONTROL.en.md)）。阶段 5（采集与媒体编排：`dx-media` 与 `dx-session` 测量链、`media` / `session --capture` CLI）已完成实现、独立验证与真机验证（2026-12-18），并按用户指示自动发布预发布 [v3.0.0-beta.6](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.6)（行为等同 2.4.9，不含后续阶段实现，待验收；`Rust CI` run `50326151361` success）；验收报告见 [阶段5-采集与媒体编排.md](docs/阶段5-采集与媒体编排.md)（英文：[STAGE5_MEDIA_CAPTURE.en.md](docs/STAGE5_MEDIA_CAPTURE.en.md)）。阶段 6（输入与触摸移植：`dx-input`、`dx-session` 触摸集成与 `input` / `session --touch` CLI）已完成实现、独立验证与真机验证（2026-12-19），并按用户指示由 `tools/auto_release.py` 自动发布预发布 [v3.0.0-beta.7](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.7)（行为等同 2.4.9，不含后续阶段实现，待验收；发布事实见验收报告 §5.3 与 [开发日志.md](开发日志.md) §67）；验收报告见 [阶段6-输入与触摸.md](docs/阶段6-输入与触摸.md)（英文：[STAGE6_INPUT_AND_TOUCH.en.md](docs/STAGE6_INPUT_AND_TOUCH.en.md)）。阶段 7（GUI 与应用集成：Rust 原生窗口 `dx-shell` 与 opt-in 的 `dx-app gui` 宿主）已完成实现与真实窗口/真机验证（2026-12-19），并按用户指示由 `tools/auto_release.py` 自动发布预发布 [v3.0.0-beta.8](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.8)（默认宿主仍是旧 pywebview `DroidExtend.exe`，行为等同 2.4.9，不含后续阶段实现，待验收；发布事实见验收报告与 [开发日志.md](开发日志.md) §69）；验收报告见 [阶段7-GUI与应用集成.md](docs/阶段7-GUI与应用集成.md)（英文：[STAGE7_GUI_APP_INTEGRATION.en.md](docs/STAGE7_GUI_APP_INTEGRATION.en.md)）。阶段 8（Android 客户端适配：触摸认证握手与滚动归一化）已完成实现与真机矩阵验证（2026-12-19），验收报告见 [阶段8-Android客户端适配.md](docs/阶段8-Android客户端适配.md)（英文：[STAGE8_ANDROID_CLIENT_AUTH.en.md](docs/STAGE8_ANDROID_CLIENT_AUTH.en.md)）；Android 客户端改动已随预发布 [v3.0.0-beta.9](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.9) 的 APK 构建生效（2026-12-19 自动发布；发布事实见验收报告 §7.3 与 [开发日志.md](开发日志.md) §71）。阶段 9（构建与升级链）已完成实现、本地验证与独立复验（2026-12-19，verifier PASS 限本地可验证边界）：`xtask` 新增 `verify-version`/`hash`/`build-info`/`build`/`release --dry-run` 子命令（构建/发布 dry-run 零副作用），安装器卸载默认保留用户数据并清理自启（`/DELETEUSERDATA` 才删数据、绝不删 token），`android/build.py` 增加 keystore 守卫，`tools/toolchain.lock.json` 固定工具链版本，`rust.yml` 增加版本/哈希校验与 Python 打包测试步骤；验收报告见 [阶段9-构建与升级链.md](docs/阶段9-构建与升级链.md)（英文：[STAGE9_BUILD_AND_UPGRADE.en.md](docs/STAGE9_BUILD_AND_UPGRADE.en.md)），证据见 `docs/evidence/stage9/`；预发布 [v3.0.0-beta.10](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.10) 已于 2026-12-19 自动发布（发布提交 `7d2bd03`，prerelease，`latest` 仍为 v2.4.9；发布事实见 [开发日志.md](开发日志.md) §73.3 与验收报告 §8.3；真实构建、UAC 安装/升级/卸载、CI runner 与 `dx-update` 端到端未验证）；旧 2.4.9 是 3.0.0 之前的默认宿主与最新稳定版（升级与回退路径见下）。阶段 10（默认宿主切换与 Python 运行时移除）已实现并随 3.0.0 正式版发布（2026-12-19）：安装后的 `DroidExtend.exe` 即 Rust GUI 宿主（由 `dx-app-3.0.0.exe` 改名，`gui` 子命令显式/隐式启动），Python 运行时、旧 pywebview 主机与 PyInstaller 打包链已移除，前端资源迁至 `rust/dx-shell/web`；验收报告见 [阶段10-3.0.0正式版与Python移除.md](docs/阶段10-3.0.0正式版与Python移除.md)（英文：[STAGE10_3_0_0_RELEASE.en.md](docs/STAGE10_3_0_0_RELEASE.en.md)），验证与发布事实见 [开发日志.md](开发日志.md) §75 与发布页 [v3.0.0](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0)（正式版，release id `488608897`，`prerelease=false`；发布后 `latest` 已指向 `v3.0.0`；发布提交 `68d2fa0`，6 个资产大小/SHA-256 见发布页与开发日志 §75.3）；2.4.9（Python 宿主）保留安装包、分支与 tag，可随时回退。阶段 11（构建/发版/测试工具链迁入 `xtask`、移除全部 Python 开发工具、修复自启项归属 MINOR-1，并修复真机完整测试发现的两个用户可见缺陷：mirror 模式按被镜像显示器原生分辨率完整输出、设置页复选框状态同步）已完成实现、本地验证与真机完整测试（2026-12-19）；正式版 [v3.0.1](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.1) 已于 2026-12-19 17:52:04 +08 发布（release id `488964569`，`prerelease=false`、`draft=false`，发布后 `latest` 已指向 `v3.0.1`；发布提交 `0278e50`，annotated tag `v3.0.1`，6 个资产大小/SHA-256 与自动追加的「### 校验」表见发布页与 [开发日志.md](开发日志.md) §77.3）；`Rust CI` 在发布提交 `0278e50` 上因 `xtask` 的 1 个 CRLF 版本重写测试失败，fix-forward 提交 `a7e9d90` 修复后 CI run `50474774336` success（tag 与产物不变，修复后本地门禁 31 套件 / 1368 passed）；独立 verifier 结论 `PASS`（本地可验证范围，带边界；BLOCKER 0 / MAJOR 0，MINOR-1..6 与 GAP-1/3/4、UNVERIFIED-2 关闭，GAP-2/5 与 UNVERIFIED-3 仍开放）；验收报告见 [阶段11-构建发版迁移与3.0.1.md](docs/阶段11-构建发版迁移与3.0.1.md)（英文：[STAGE11_NATIVE_TOOLCHAIN_AND_3_0_1.en.md](docs/STAGE11_NATIVE_TOOLCHAIN_AND_3_0_1.en.md)），证据见 `docs/evidence/stage11/`。阶段 12（3.0.2 hotfix）修复了 2.4.9 应用内更新失败的问题：2.4.9 的旧更新器把 `/DIR=D:\` 传给安装程序，Inno Setup 拒绝驱动器根目录并报「您必须输入一个带驱动器盘符的完整路径」，安装以退出码 1 结束；3.0.2 安装器在 `InitializeWizard` 中识别不可用的 `/DIR` 值并回退到旧的安装路径或默认目录（安装日志记录 `Ignoring unusable /DIR value`），合法的 `/DIR` 不受影响；真实 2.4.9→3.0.2 升级两次成功（19:58 早期构建 20.28 s；20:40 最终冻结包 `6e5b974f…` 6.12 s，用户点击 UAC，退出码 0）与升级后冒烟 9/9 通过。验收报告见 [阶段12-修复2.4.9应用内更新失败与3.0.2.md](docs/阶段12-修复2.4.9应用内更新失败与3.0.2.md)（英文：[STAGE12_FIX_2_4_9_IN_APP_UPDATE_AND_3_0_2.en.md](docs/STAGE12_FIX_2_4_9_IN_APP_UPDATE_AND_3_0_2.en.md)）；正式版 [v3.0.2](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.2) 已于 2026-12-19 21:52:35 +08 发布（release id `489128311`，`prerelease=false`、`draft=false`，发布后 `latest` 已指向 `v3.0.2`；发布提交 `de34e9a`，annotated tag `v3.0.2`，6 个资产大小/SHA-256 与自动追加的「### 校验」表见发布页与 [开发日志.md](开发日志.md) §78.3）；`Rust CI` run `50495409668` 在发布提交 `de34e9a` 上 success。阶段 13（3.1.0：启动一次 UAC 自提权、去 PowerShell/cmd 窗口与日志两档）已完成实现、真机验证与独立 verifier 复核（2026-12-20）：GUI 与 `--fix-display` 在启动时经 `ShellExecuteExW runas` 自提权一次，整个会话内驱动启用/禁用/重启不再弹 UAC（`consent.exe` 全程 1 次、关窗 0 次）；设备节点操作改为原生 `pnputil`，`reg`/`schtasks`/采集/ffmpeg/adb 等全部隐藏运行，托盘通知改原生气泡；日志默认与 2.x 一样简洁（本地时间、无 `[INFO]`/`[DEBUG]`、隐藏 `[native]` 诊断与鼠标绘制细节），设置页新增「完整日志」开关（`logVerbose`）。真机证据：扩展屏 UAC 自提权探针 21/22（唯一失败为非提权探针 `WM_CLOSE` 被 UIPI 拦截）+ 手动关窗 5/5；最终 exe 全量 e2e 163/163；日志探针 28/28 与 34/34；GUI 稳定性按用户要求提前收束（21 分钟、43 采样、4 次交互正常、存活）。验收报告见 [阶段13-UAC自提权去窗口与日志两档.md](docs/阶段13-UAC自提权去窗口与日志两档.md)（英文：[STAGE13_UAC_ELEVATION_WINDOWLESS_LOGS.en.md](docs/STAGE13_UAC_ELEVATION_WINDOWLESS_LOGS.en.md)），证据见 `docs/evidence/stage13/`；3.1.0 正式版已于 2026-12-20 03:10:16 +08 发布（[v3.1.0](https://github.com/Blank2007/DroidExtend/releases/tag/v3.1.0)，release id `489368747`，`Rust CI` run `50527994026` success），发布事实见验收报告 §5.2 与 [开发日志.md](开发日志.md) §79。 阶段 14（3.2.0：补齐五个缺失功能——程序内更新、数据线测速、光标绘制检测与 USB 驱动安装）已完成实现、真机验证与独立 verifier 复核（2026-12-20）。3.0/3.1 有 5 个界面入口返回 `E_UNIMPLEMENTED`（「检查更新」「下载并安装」「测一下数据线速度」「光标绘制检测」「安装 USB 驱动」），用户反馈 3.0.2 点「检查更新」报「act checkUpdate 未实现」，3.2.0 全部补齐，行为对齐 2.4.9 旧 Python 版：`dx-update` 从脚手架变为完整实现（WinHTTP、手动重定向 + 域名白名单、SHA-256/size/MZ/PE 校验、`.part` 原子落盘、256 KB 进度、取消、200 MB 上限、`apply_update.ps1` 等当前 PID 退出 ≤180 s → 静默 `/SILENT /NORESTART /DIR=<安装目录>` → 重启新 exe → 删安装包/脚本 → `apply_update.log`）；启动约 3 秒后按「启动时自动检查新版本」自动检查一次（含测试版按「测试版也算上」），发现新版发托盘通知、未投屏且该版本未提示过时弹窗；「测一下数据线速度」约 6 秒（`adb reverse tcp:27199` + 手机 `toybox nc` 统计回传），实测 745.9 Mbps（UI 探针）/ 505.4 Mbps（测速探针）→ 建议码率上限 559 / 379 Mbps，当前码率上限更高时自动下调保存；「光标绘制检测」读取 15 个系统光标并输出 `diagnostics\cursor-report-YYYYMMDD-HHMMSS.zip`（45 个形状文件 + `report.txt` + `profile.json` + 最近 400 行日志）并打开目录；「安装 USB 驱动」检查随包 `tools\usb_driver\android_winusb.inf`，本程序因授权原因未随包提供，改为打印并打开官方下载地址。证据：最终门禁 39 suites / 1458 passed / 0 failed / 4 ignored（fmt / clippy / verify-version / 英文环境全绿；`xtask check` 未在最终轮重跑，首轮失败为 xtask TMP 隔离目录的完整性级别导致更新安装测试挂起，属环境限制，见验收报告 §4.1）；GUI 探针 `probe_ui_actions_final` 19/19；`probe_linkspeed_final` 8/8；全量镜像 e2e 163/163；真实更新链（3.0.9 测试构建 → 已发布 3.1.0）实测 27/28，唯一失败项为 3.1.0 旧构建无自动检查日志，属预期；最终 exe `dx-app-3.2.0.exe` 5,450,240 B（SHA256 `d8b829f3…b002fb`，2026-12-20 15:32 冻结）；APK `DroidExtend.apk` 157,987 B（SHA256 `37064405…4fab96`，vc80）；Setup `DroidExtend-Setup-3.2.0.exe` 28,322,162 B（SHA256 `74f1c6d5…655ff4`，README 定稿后构建并冻结）；40 分钟稳定性按用户要求未重跑（沿用阶段 13 提前结束记录）。验收报告见 [阶段14-补齐五个缺失功能：程序内更新测速光标检测与USB驱动.md](docs/阶段14-补齐五个缺失功能：程序内更新测速光标检测与USB驱动.md)（英文：[STAGE14_IN_APP_UPDATE_LINKSPEED_CURSOR_USB_DRIVER.en.md](docs/STAGE14_IN_APP_UPDATE_LINKSPEED_CURSOR_USB_DRIVER.en.md)），证据见 `docs/evidence/stage14/`，决策见 ADR-016。**3.2.0 正式版已于 2026-12-20 16:57:16 +08 发布**为 [v3.2.0](https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.0)（release id `489853263`，`prerelease=false`、`draft=false`，发布后 `latest` 指向 `v3.2.0`；发布提交 `aad2267`，annotated tag `v3.2.0`，6 个资产大小/SHA-256 与自动追加的「### 校验」表见发布页与 [开发日志.md](开发日志.md) §80.3）。`Rust CI` 在发布提交 `aad2267` 上因测试 `cursor_report_smoke_writes_zip` 依赖开发机系统光标位图而失败（run `50604604707`），fix-forward 提交 `4819fd4` 改为按报告尺寸校验布局契约后 run `50606353692` success（tag 与产物不变）。发布后两次 3.0.9→3.2.0 补测完成了发现新版、下载 28,322,162 B 并通过校验、写 `apply_update.ps1` 交接与弹出 UAC（各 1 次），但两次 UAC 均未在 2 分钟时限内被确认（Setup 退出码 2），**3.2.0 安装器自身的静默安装未在真机完成**；完整静默升级链由 3.0.9→3.1.0 的 27/28 覆盖（见验收报告 §5.2）。阶段 15（3.2.1：修复图标 / 托盘激活与安装目录提示）已完成实现与独立验证（2026-12-20），针对用户同日反馈的三项：① **窗口与托盘图标丢失**——根因是 `dx-app` 的 exe 原本没有 Win32 图标资源（`ExtractIconExW` 返回 0 组），`dx-shell` 创建的窗口未设 `WM_SETICON`，托盘用的是系统通用图标（`IDI_APPLICATION`），`DroidExtend.ico` 只在安装时随包放到 `{app}` 供快捷方式和 Setup 引用，程序本身从未加载；3.2.1 新增 `dx-shell/src/icon.rs` 内嵌 `DroidExtend.ico` 并在运行时加载（优先读 exe 同目录的 `DroidExtend.ico`，否则用内嵌的那份；按 `SM_CXSMICON` / `SM_CXICON` 生成小 / 大图标，`WM_SETICON` 设给窗口与托盘，失败才回退通用图标），`dx-app/build.rs` 在构建时由 `DroidExtend.ico` 生成 `.res` 并嵌进 exe（7 个 `RT_ICON` + 1 个 `RT_GROUP_ICON`）；验证：`ExtractIconExW(dist/dx-app-3.2.1.exe,-1)=1`，从 exe 提取的 32 / 16 像素与 ICO 帧一致，非提权探针 `WM_GETICON` 返回的小 / 大图标 RGBA 与 ICO 32 / 16 完全一致且不等于系统默认图标，截图里标题栏、任务栏、固定按钮与托盘溢出弹窗首格均为 **D** 图标。② **安装目录「写死」与不知名目录**——实际不是写死的：ISS 默认 `DefaultDirName={localappdata}\Programs\{#AppName}`、`UsePreviousAppDir=yes`，首次安装用默认目录，检测到旧版本时沿用卸载注册表（「应用和功能」）记录的旧安装位置；用户自 2026-10-19 起就装在 `D:\DroidExtend`，3.2.0 升级时复用了该目录，并未新建目录；3.2.1 在安装向导第一页加入提示「检测到已安装的旧版本，默认沿用上一次的安装位置（记录在 Windows 的“应用和功能”里，不是写死的路径）。想装到别处请点“浏览”。」（不会改动用户选择的目录），、去掉桌面快捷方式任务的 `checkedonce` 并设 `[Setup] UsePreviousTasks=no`（不继承旧版取消勾选状态；否则 3.2.0 的 `Deselected Tasks: desktopicon` 会让升级后桌面快捷方式仍不刷新），升级时默认勾选并刷新桌面快捷方式（带 `gui` 参数）。③ **最小化到托盘后点快捷方式无法再次打开**——根因是主实例以管理员身份运行（启动时一次 UAC 自提权），隐藏到托盘后点快捷方式启动的非管理员第二实例用 `FindWindowW` + `ShowWindow` 跨进程显示提权主窗口，被 UIPI 拦截（`ShowWindow` 返回 0、`GetLastError=5 ACCESS_DENIED`），窗口保持隐藏、第二实例静默退出；3.2.1 在 `dx-shell/src/single.rs` 新增命名自动重置事件 `Local\DroidExtend.Activate`（`ActivateSignal`、`OpenEventW EVENT_MODIFY_STATE` + `AllowSetForegroundWindow(ASFW_ANY)` + `SetEvent`），主实例监听事件并 `show_window`（`SW_RESTORE` / `SW_SHOW` + `SetForegroundWindow`，日志写 `window shown from tray`），第二实例发完事件即退出 0，不再触发提权 / UAC；另加测试钩子 `DX_INSTANCE_SUFFIX`（单实例 mutex / 事件名后缀）与 `DX_TEST_AUTO_QUIT_MS`（仅测试用）。证据：`dx-shell` 单测 57 passed / 0 failed（含 `icon` 4 个与 `single` 6 个：`activation_event_signal_wakes_the_primary`、`instance_suffix_filters_and_appends` 等）；最终 exe `dx-app-3.2.1.exe` 5,522,944 B（SHA256 `8789a59d…a3c407`，含 v3.2.1 changelog 资产，2026-12-20 21:50:56 构建）；APK `DroidExtend.apk` 157,987 B（SHA256 `cc575668…c45d`，versionCode 81）；`DroidExtend.ico` 27,428 B（7 个 PNG 条目：16/24/32/48/64/128/256）；提权激活探针 17/17（管理员主实例 + 非管理员第二实例 `gui` 参数 → 无 UAC、窗口重新显示并到前台、日志 `window shown from tray`）；非提权探针 ALL_OK（`WM_GETICON` 小/大图标 RGBA 与 ICO 16/32 帧一致且不等于系统默认图标；第二实例 0.02 s 退出 0；窗口恢复并前置；最终 exe `8789a59d…`）；托盘溢出最终 exe 复核 托盘溢出弹窗首格为 D 图标（最终 exe `8789a59d…` 复核，截图 `tray2/crop-overflow.png`）；安装器真机升级（`D:\DroidExtend` 3.2.0 → 3.2.1：复用目录提示、桌面快捷方式刷新带 `gui`、图标、3.2.1 启动）真机升级通过（17/17；首轮未加 `UsePreviousTasks=no` 时 16/17、修复后 17/17）：3.2.0 → 3.2.1 覆盖升级，`/SILENT` 未带 `/DIR` 沿用 `D:\DroidExtend`、未新建目录，桌面快捷方式参数由空刷新为 `gui`，exe 图标资源 0→1，升级后 3.2.1 启动并干净退出；全量镜像 e2e **163/163**（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22；2026-12-20 22:12:53–22:19:04，最终 exe `8789a59d…`）；门禁 39 suites / 1465 passed / 0 failed / 4 ignored；fmt / clippy / tests / verify-version / EN 全绿；40 分钟稳定性按用户要求未重跑（沿用阶段 13 提前结束记录）。验收报告见 [阶段 15 验收报告](docs/阶段15-图标托盘激活与安装目录修复.md)（英文：[STAGE15_ACCEPTANCE.en.md](docs/STAGE15_ICONS_TRAY_ACTIVATION_INSTALLER.en.md)）；**3.2.1 正式版发布**见 [v3.2.1](https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.1)（2026-12-20 发布；发布记录见验收报告 §5.2）。阶段 16（3.2.2：修复跨重启后虚拟屏无法启用与错误信息）已完成实现与独立验证（2026-12-21），针对用户 2026-12-21 反馈的「开机自动投屏 / 重试失败：驱动操作没有成功：Microsoft PnP 工具」「准备拓展屏失败: vdd: 设备节点存在，但屏幕未激活」：根因是 3.1.0 去 PowerShell 窗口时 `vdd.rs` 把驱动设备节点的开关 / 重启改成纯 `pnputil`，而因「退出时彻底关闭虚拟屏」（`vdd_off_mode=deep`）跨重启被禁用的节点（`ROOT\DISPLAY\0001`，Problem 22）上，提权运行 `pnputil /enable-device` 仍返回退出码 1167「设备没有连接」（PowerShell `Enable-PnpDevice -InstanceId 'ROOT\DISPLAY\0001' -Confirm:$false` 真机验证 4.3 s 可恢复）；`pnputil` 的中文输出是 OEM 代码页（GBK）却按 UTF-8 解码成乱码，GUI `first_line()` 只取首个非空行而只剩「Microsoft PnP 工具」标题行，`display.rs` 的 `extend_inner` 又丢弃 `ensure_on` 的错误只报「设备节点存在，但屏幕未激活」。3.2.2 让 `dx-display` 的 `vdd.rs` 在 `pnputil` 失败且非用户取消 UAC（1223）/ 无节点（4）时回退到隐藏窗口（`CREATE_NO_WINDOW`）的 PowerShell `Enable-PnpDevice` / `Disable-PnpDevice -Confirm:$false` 并校验状态（开关超时 30 s、重启 40 s，新增 7 个单测），`win32.rs` 新增基于 `GetOEMCP` + `MultiByteToWideChar` 的 `decode_oem()` 修正 `pnputil` 输出乱码，`display.rs` 把驱动错误详情拼进最终错误，`dx-app` 的 `gui.rs` 用 `message_summary()` 合并全部非空行输出完整原因；设置无需改动。验证：提权扩展屏真机探针 **21/21**（2026-12-21 01:57:37–01:58:10，经 `admin_service` 提权，最终 exe `50723fe4…`）：先 `pnputil /disable-device` 制造禁用态（Problem 22）→ 启动 `DroidExtend.exe --stream` 自动重新启用节点（日志「虚拟屏已重新启用」）→ 拓展屏 `\\.\DISPLAY40` 为 1920x1080@60 at (-1920,0) → 投屏开始 +6.5 s、首帧 +10.0 s、统计 +18.5 s「采集 60 fps · 发送 10.0 Mbps · 手机 收 60 fps / 显示 60 fps · 16 ms」，流中 `display status` 为 `{monitors:2, ours:1, state:ready, vdd_enabled:true, node problem 0 OK}`，审计 134 个样本 0 个可见控制台窗口 / 0 个新增 shell 子进程，WM_CLOSE 1.0 s 退出 0 并记录「收尾完成，退出。」，`deep` 关闭后节点回到 Problem 22；同一次开机内 `pnputil /enable-device` 直接成功（`fallback_used=False`），跨重启 1167 场景另行真机验证 `pnputil` 失败 1167 + PowerShell `Enable-PnpDevice` 成功，回退与双失败路径由单测 / 集成测试覆盖；全量镜像 e2e 163/163（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22；2026-12-21 01:58:48 起，exe `50723fe4…` + APK vc82；minor1 首轮 18/22 系用户真实开机自启计划任务 `\DroidExtend` 干扰，管理员备份并临时移除后重跑 22/22，随后恢复任务）；安装器仅版本号变化，3.2.1 → 3.2.2 静默升级真机检查 通过（20/20；Setup `/SILENT /NORESTART` 覆盖 `D:\DroidExtend` 3.2.1→3.2.2，用时约 3.2 s，注册表 DisplayVersion 3.2.2、安装位置 `D:\DroidExtend` 不变、无新目录、桌面快捷方式参数 `gui`、exe 图标资源 1 组、安装后 3.2.2 启动并干净退出）；门禁 39 suites / 1473 passed / 0 failed / 4 ignored；fmt / clippy / tests / verify-version / EN 全绿；独立复核 带条件 PASS（BLOCKER 0 / MAJOR 0 / MINOR 2 / OBS 8，见 `docs/evidence/stage16/verifier-report.md`）；发布说明 `dist/notes-3.2.2.release.md`（哈希见验收报告 §5.2）；40 分钟稳定性未重跑（沿用阶段 13 提前结束记录）。验收报告见 [阶段 16 验收报告](docs/阶段16-修复跨重启后虚拟屏无法启用与错误信息.md)（英文：[STAGE16_ACCEPTANCE.en.md](docs/STAGE16_FIX_CROSS_REBOOT_VDD_ENABLE_AND_ERRORS.en.md)）；**3.2.2 正式版发布**见 [v3.2.2](https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.2)（2026-12-21 02:36:43 +08 发布，release id 490295141，发布提交 `18782e7`，CI run 50664141996 success；发布事实见验收报告 §5.2）。

---

## 已知限制（3.3.0）

3.3.0 沿用 3.0.0 的 Rust GUI 宿主（`rust/`）。下面这些地方和 2.4.9 不一样，或者还没验证到：

* **3.0.2 / 3.1.0 需要手动装一次新版**：程序内更新（「检查更新」「下载并安装」）从 3.2.0 才可用，更早的版本里没有这套实现——如果现在装的是 3.0.2 或 3.1.0，请从 [Releases](https://github.com/Blank2007/DroidExtend/releases) 手动下载当前版本 `DroidExtend-Setup-3.3.0.exe` 覆盖安装一次，之后程序内更新才可用（3.2.0 起已有程序内更新，3.2.0 → 3.2.1 → 3.2.2 → 3.3.0 直接走程序内更新即可）。3.2.0 的 exe 由 4.90 MB 增至 5.45 MB（新增更新、测速、光标检测等实现）；3.2.1 的 exe 为 5,522,944 B（约 5.52 MB），APK 157,987 B（versionCode 81）；3.2.2 的 exe 为 5,573,632 B（约 5.57 MB，SHA256 `50723fe4…37649`），APK 157,987 B（versionCode 82）；3.3.0 的 exe 为 5,668,352 B（约 5.67 MB，SHA256 `219a782a…71187b`），APK 162,083 B（versionCode 84，SHA256 `d34c8763…f4907c`）。
* **更新校验没有代码签名与结果回执**：程序内更新依赖 GitHub API 的 `sha256` 字段与发布正文里的校验表核对更新包（再加上字节数、`MZ`/PE 检查），**校验不过就不装**；本程序没有代码签名证书（安装器仍未签名），也没有安装结果回执（`apply_update.log` 只写在更新目录里），相关工作仍留在 ADR-008 的后续项。
* **IE 系统代理不支持 PAC**：程序内更新的代理顺序是 环境变量 > IE 系统代理（`WinHttpGetIEProxyConfigForCurrentUser`）> 直连；系统代理配置为 PAC（自动配置脚本）时不会解析，必要时请设置 `HTTP_PROXY` / `HTTPS_PROXY` 或使用直连。
* **「测一下数据线速度」需要手机上有 `toybox nc`**：测速约 6 秒（`adb reverse tcp:27199`，手机端 `toybox nc 127.0.0.1 27199` 回传统计），精简 ROM 没有 `nc` 时会失败；投屏中测速会提示结果偏低，先停流再测更准。
* **USB 驱动没有随包提供**：因授权原因本程序不附带 Google 的 USB 驱动（需要随包 `tools\usb_driver\android_winusb.inf`，本仓库没有），点「安装 USB 驱动」会打印并打开官方下载地址 `https://developer.android.com/studio/run/win-usb`，并提示先把手机通知栏的「USB 用途」改成「传输文件 / MTP」；随包驱动存在时会隐藏运行 `pnputil /add-driver <inf> /install`。
* **UAC 与升级边界**：3.1.0 起 GUI 启动时只请求一次管理员权限（`ShellExecuteExW runas`；取消或失败会弹窗说明并退出，退出码 1）；安装器仍是 `PrivilegesRequired=admin`，安装本身仍会弹一次 UAC。阶段 13 在真机上验证了启动自提权（整个扩展屏会话期间 `consent.exe` 只出现 1 次，流开始后 0 次，关窗收尾 0 次）；阶段 13 的安装器相对 3.0.2 仅改 AppVer 与内嵌 README，没有重新演练真实安装 / 升级 / 卸载（3.0.2 已演练两次 2.4.9→3.0.2 升级）；3.2.0 安装器沿用同一脚本（版本号与内嵌 README 随 3.2.0 更新）；2.4.9→3.0.2、3.0.9→3.1.0 的静默升级已演练；发布后两次 3.0.9→3.2.0 补测完成了发现新版、下载 28,322,162 B 并校验、写 `apply_update.ps1` 交接与弹出 UAC，但两次 UAC 都未在 2 分钟时限内确认（Setup 退出码 2），**3.2.0 安装器自身的静默安装未在真机完成**（3.2.0 Setup 与 3.1.0 共用同一 Inno 脚本，仅 AppVer 与内嵌 README 变化；见验收报告 §5.2）。阶段 15 新增：主实例隐藏到托盘后，点快捷方式启动的非管理员第二实例通过命名事件 `Local\DroidExtend.Activate` 唤醒提权主实例（`AllowSetForegroundWindow(ASFW_ANY)` + `SetEvent`，无 UAC，不再依赖跨进程 `ShowWindow`）；安装目录不是写死的——首次安装默认 `%LOCALAPPDATA%\Programs\DroidExtend`，检测到已安装旧版本时沿用「应用和功能」（卸载注册表）里记录的上一次安装位置，安装向导第一页会提示，想装别处点「浏览」；升级时桌面快捷方式任务默认勾选并刷新（带 `gui` 参数；`[Setup] UsePreviousTasks=no` 不继承旧版取消勾选状态，`desktopicon` 去掉 `checkedonce`）；3.2.1 起 `DroidExtend.exe` 自带 Win32 图标资源（窗口、任务栏、托盘与文件图标）；阶段 15 安装器真机升级（3.2.0 → 3.2.1）真机升级通过（17/17；首轮未加 `UsePreviousTasks=no` 时 16/17、修复后 17/17）：3.2.0 → 3.2.1 覆盖升级，`/SILENT` 未带 `/DIR` 沿用 `D:\DroidExtend`、未新建目录，桌面快捷方式参数由空刷新为 `gui`，exe 图标资源 0→1，升级后 3.2.1 启动并干净退出。阶段 16 新增：安装器仅版本号随 3.2.2 变化（ISS `AppVer` 3.2.2），3.2.1 → 3.2.2 静默升级真机检查 通过（20/20；Setup `/SILENT /NORESTART` 覆盖 `D:\DroidExtend` 3.2.1→3.2.2，用时约 3.2 s，注册表 DisplayVersion 3.2.2、安装位置 `D:\DroidExtend` 不变、无新目录、桌面快捷方式参数 `gui`、exe 图标资源 1 组、安装后 3.2.2 启动并干净退出）；3.2.2 的启动、提权与托盘行为沿用 3.2.1。
* **Rust crates 第三方许可清单仍缺**：`第三方组件许可.txt` 只列主要第三方组件（VDD、nefcon、FFmpeg、adb、R8/D8、WebView2、Inno Setup 与没有用到的），未包含完整 Rust crates 许可报告（`cargo metadata` / `cargo deny`）。
* **多指触摸、锁屏等场景未在真机上验证**：阶段 6 的多指驳回、锁屏限制等只在 loopback 与单元测试覆盖；Win32 `SendInput` 被拒绝/吞掉的分支只在源码层审查。触摸认证默认 `compat`（旧 2.4.9 APK 仍可连）；`strict` 会拒绝旧 APK 的触摸。
* **开机自启与非提权模式**：正常启动时程序已自提权，显式开启自启会通过 `schtasks /Create /SC ONLOGON /RL HIGHEST` 写入计划任务；在以 `--no-elevate` / `DX_NO_ELEVATE` 启动的非提权模式下，`schtasks` 返回 `Access is denied`，会回退写入 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 自己的值并记录日志「已设置开机自动启动：…」，关闭时删除；外来项（指向其它副本）保留并记录日志，不会清掉。
* **触摸通道关闭再打开后的第一次点按用于重连**：Android `InputClient` 只在写失败时才发现旧连接已断开，重新开启触摸后的第一次点按会触发重连（该次点按不生效），之后恢复正常；3.0.0 APK 同样行为（`classes.dex` 相同），不是 3.1.0 的回归。
* **真机完整测试与剩余边界**：阶段 13 用最终 exe `a3d1daaf…` 完成 mirror 全量真机 e2e 163/163（2026-12-20：mirror60 47/47、mirror30 24/24、mirror120 首轮 23/24、单跑 24/24、auto 26/26、ui 20/20、minor1 22/22）；扩展屏 UAC 自提权探针 21/22（唯一失败为非提权探针 `WM_CLOSE` 被 UIPI 拦截）加用户手动关窗收尾 5/5，`consent.exe` 全程仅 1 次、关窗 0 次、无控制台/shell 窗口；日志探针 28/28 与 34/34；阶段 13 的 GUI 稳定性测试按用户要求于 21 分钟提前结束（1260 s / 2400 s，43 采样，4 次交互正常，存活，RSS 27.15 MB），**没有跑满 40 分钟**（阶段 11 曾 PASS 一次 40 分钟：16:44:40 启动，2403.8 s，samples 80，证据 `docs/evidence/stage11/real-device/stability/`）；阶段 14 用最终 exe `dx-app-3.2.0.exe`（5,450,240 B，SHA256 `d8b829f3…b002fb`）完成最终门禁 39 suites / 1458 passed / 0 failed / 4 ignored（fmt / clippy / verify-version / 英文环境全绿；`xtask check` 未在最终轮重跑，首轮失败为 xtask TMP 隔离目录完整性级别导致的更新安装测试挂起，属环境限制）、GUI 自动化探针 `probe_ui_actions_final` 19/19（自动检查 + 手动检查、光标报告 zip 15 光标/47 条目/45 shapes、USB 驱动文案与 URL 并关闭打开的 Edge 窗口、测速 93.24 MB/s = 745.9 Mbps → 559 Mbps）、`probe_linkspeed_final` 8/8（63.18 MB/s = 505.4 Mbps → 379 Mbps 并自动下调，单条日志）、全量镜像 e2e 163/163（15:49–15:55）与真实更新链 3.0.9 测试构建 → 3.1.0 实测 27/28（唯一失败项为 3.1.0 旧构建无自动检查日志，属预期，非缺陷）；发布后两次 3.0.9→3.2.0 补测完成发现、下载校验、交接与 UAC 弹出，但 UAC 未在 2 分钟时限内确认（Setup 退出码 2，未安装；attempt 2 为 23/28），3.2.0 安装器自身的静默安装未在真机完成；40 分钟稳定性按用户要求未重跑（沿用阶段 13 的 21 分钟记录）；多指触摸、锁屏/来电中断与 Win32 `SendInput` 异常分支仍沿用阶段 6 的未验证边界；阶段 15 用最终 exe `dx-app-3.2.1.exe`（5,522,944 B，SHA256 `8789a59d…a3c407`）验证图标资源（`ExtractIconExW` 返回 1 组图标、提取的 32 / 16 像素与 ICO 帧一致；非提权探针 `WM_GETICON` 与 ICO 32 / 16 的 RGBA 完全一致且不等于系统默认图标；托盘溢出首格为 **D** 图标）、提权激活探针 17/17（管理员主实例 + 非管理员第二实例 `gui` 参数 → 无 UAC、窗口重新显示并到前台、日志 `window shown from tray`）、非提权探针 ALL_OK（`WM_GETICON` 小/大图标 RGBA 与 ICO 16/32 帧一致且不等于系统默认图标；第二实例 0.02 s 退出 0；窗口恢复并前置；最终 exe `8789a59d…`）、托盘溢出最终 exe 复核 托盘溢出弹窗首格为 D 图标（最终 exe `8789a59d…` 复核，截图 `tray2/crop-overflow.png`）、全量镜像 e2e **163/163**（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22；2026-12-20 22:12:53–22:19:04，最终 exe `8789a59d…`）、最终门禁 39 suites / 1465 passed / 0 failed / 4 ignored；fmt / clippy / tests / verify-version / EN 全绿、安装器真机升级（3.2.0 → 3.2.1：复用目录提示、桌面快捷方式刷新带 `gui`、图标与 3.2.1 启动）真机升级通过（17/17；首轮未加 `UsePreviousTasks=no` 时 16/17、修复后 17/17）：3.2.0 → 3.2.1 覆盖升级，`/SILENT` 未带 `/DIR` 沿用 `D:\DroidExtend`、未新建目录，桌面快捷方式参数由空刷新为 `gui`，exe 图标资源 0→1，升级后 3.2.1 启动并干净退出、`dx-shell` 单测 57 passed / 0 failed（含 `icon` 4 个与 `single` 6 个）；40 分钟稳定性阶段 15 按用户要求未重跑（沿用阶段 13 的 21 分钟提前结束记录，不做 PASS 声明）。阶段 16 用最终 exe `dx-app-3.2.2.exe`（5,573,632 B，SHA256 `50723fe4…37649`）验证提权扩展屏真机探针 **21/21**（禁用节点 Problem 22 → 自动重新启用并投屏 1920x1080@60、首帧 +10.0 s、统计 60 fps / 10.0 Mbps、审计 134 样本 0 可见控制台窗口 / 0 新增 shell 子进程、关闭后节点 Problem 22；跨重启 1167 回退另行真机验证 + 单测覆盖）、全量镜像 e2e 163/163（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22；2026-12-21 01:58:48 起，exe `50723fe4…` + APK vc82；minor1 首轮 18/22 系用户真实开机自启计划任务 `\DroidExtend` 干扰，管理员备份并临时移除后重跑 22/22，随后恢复任务）、最终门禁 39 suites / 1473 passed / 0 failed / 4 ignored；fmt / clippy / tests / verify-version / EN 全绿、独立复核 带条件 PASS（BLOCKER 0 / MAJOR 0 / MINOR 2 / OBS 8，见 `docs/evidence/stage16/verifier-report.md`）；40 分钟稳定性阶段 16 未重跑（沿用阶段 13 的 21 分钟提前结束记录，不做 PASS 声明）。
* **阶段 17 真机验证与边界**：3.3.0 的 exe `fcdebe87…` + APK vc83 完成全量镜像 e2e **163/163**（2026-12-21 23:00:59–23:06:59：mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22；minor1 运行时临时移除用户真实开机自启计划任务 `\DroidExtend` 后跑完并已恢复）与真机探针 `verify_330b` 46/46（主界面四项指标与采集显卡显示、切换 NVIDIA / AMD 采集卡、触摸关闭期间 12 次点按 0 次 behind、运行中开关触摸与 reverse 增删）；17b 在 exe `C89D4D64…`（5,662,720 B）+ APK vc84 上实测通过：`quick17b`（`capture_gpu=1|AMD Radeon(TM) 610M` + `hevc_amf` + mirror 60）走 ddagrab 出画面（日志「ddagrab 采集已开始 2560x1600@60」「编码器 hevc_amf / 采集 ddagrab」「采集显卡: AMD Radeon(TM) 610M」「first frame rendered」），主界面投屏前显示「虚拟显示器 - · AMD Radeon(TM) 610M」、投屏中显示「\.\DISPLAY1 · AMD Radeon(TM) 610M」与「采集 61 fps / 发送 6.4 Mbps / 手机 60 fps / 上屏 21 ms」（截图 `D:\probe_test\stage17\quick17b\01_main_before.png`、`02_main_stream.png`）；Android 自动退出探针 T1 实测主机停止投屏后 5.41 s / 5.43 s 退到后台（两次一致），用户 2026-12-22 实测确认正常；最终交付 exe `219a782a…`（5,668,352 B）相对 `C89D4D64…` 仅内嵌文案（含 MITNC-1.0 许可说明）、日期与两处等价写法更新（功能代码相同，未再跑真机）；APK 因 `Terms.java` 许可文案更新重建（仍 vc84，`d34c8763…`，未再真机安装验证）；3.3.0 起项目许可改为 MITNC-1.0（MIT + NO CLAUDE，见第九节）；40 分钟稳定性未重跑；NVIDIA 控制面板无法识别虚拟屏属平台限制（见常见问题）。
* **`STAGE` 常量仍为 7 / `gui-app-integration`**：这是历史值，`--version` 输出 `DroidExtend 3.3.0 (stage 7: gui-app-integration)`。

---

## 系统要求

| | |
|---|---|
| **电脑** | Windows 10 / 11（64 位）。宿主是 Rust 原生程序，3.0.0 起安装包不含 Python 运行时（也没有 `_internal\`）；界面仍由系统自带的 Edge WebView2 渲染，Win11 自带；Win10 上缺了的话，程序启动时会弹框说明并打开下载页，装一次就好 |
| **手机** | Android 5.0（API 21）及以上，一根能传数据的 USB 线（很多充电线只充电），打开 USB 调试 |
| **显卡** | NVIDIA 卡走 NVENC、AMD 卡走 AMF；两样都没有时用 ffmpeg 的 libx264 在 CPU 上编码，能跑，但帧率会低一些 |
| **Python** | 不需要（3.0.0 起安装包不再包含 Python 运行时；3.0.1 起构建 APK / exe / 安装包与发版全部由 `cargo xtask` 完成，仓库不再含 Python 开发工具） |
| **不需要** | 不用手动装手机 App（程序会把 `dist/DroidExtend.apk` 推过去）、不用 Wi-Fi、不用同一个网段、不用 root |

---

## 〇、安装（推荐，双击下一步就行）

双击 **`DroidExtend-Setup-<版本号>.exe`** → 一路“下一步”。
**第一个页面就是“选择安装位置”**：首次安装默认装在下面这个目录，想换地方点旁边的“浏览…”。如果电脑上已装过旧版本，安装向导会沿用「应用和功能」里记录的上一次安装位置（不是写死的路径），并在第一页提示「检测到已安装的旧版本，默认沿用上一次的安装位置（记录在 Windows 的“应用和功能”里，不是写死的路径）。想装到别处请点“浏览”。」——想换位置同样点“浏览…”。

* 首次安装默认装到 `%LOCALAPPDATA%\Programs\DroidExtend`（可以改）；检测到旧版本时沿用上一次的安装位置（见上），**安装时会弹一次 UAC**，点“是”之后装完直接能用
* 自动建开始菜单和桌面快捷方式（升级安装时桌面快捷方式默认勾选并刷新，带 `gui` 参数）；想卸载就点开始菜单里的 **卸载 DroidExtend**
* 安装包约 28 MB（3.0.0 起不含 Python 运行时与 `_internal\`），里面已经打包好 ffmpeg、adb、虚拟显示器驱动文件和手机端 APK，
  **装完不需要再准备任何东西**
* 3.0.0 起安装的 `DroidExtend.exe` 是 Rust GUI 宿主（由 `dx-app-<版本>.exe` 改名而来）；开始菜单、桌面快捷方式和开机自启都以 `gui` 子命令启动。升级安装时 Inno Setup 不会运行旧卸载器：安装器会先结束运行中的 `DroidExtend.exe`，以 `UninstallLogMode=overwrite` 覆盖旧卸载日志（旧 2.4.9 日志里 `{app}\*` 等兜底删除记录被丢弃，所以升级后再卸载不会误删设置），并用 `[InstallDelete]` 清掉旧 `_internal` / `_runtime` 目录；`settings.json` 备份是防御性的（新文件就位后若缺失则恢复）；同时清理旧的自启项（计划任务 `DroidExtend` 与注册表 `HKCU\...\Run`），程序启动时也会把不含 `gui` 的旧自启命令重写；3.2.1 起 `DroidExtend.exe` 内嵌图标资源（窗口、任务栏、托盘与 exe 文件图标都是 **D** 图标；exe 同目录的 `DroidExtend.ico` 若存在则优先使用，否则用内嵌的那份）
* 3.0.2 起安装器兼容 2.4.9 应用内更新的旧传参：旧更新器会传 `/DIR=D:\`，Inno Setup 会因驱动器根目录不是合法安装路径而报错退出；3.0.2 的 `InitializeWizard` 会检测不可用的 `/DIR` 并回退到旧的安装路径（从卸载注册表读取）或默认目录，安装日志记录 `Ignoring unusable /DIR value`，合法 `/DIR=` 值保持原样
* 卸载默认保留 `settings.json`、日志与缓存（升级安装后再卸载同样默认保留），只有带 `/DELETEUSERDATA` 参数运行卸载程序时才一并删除用户数据；虚拟显示驱动始终保留，需要另外去设备管理器卸载
* 2.4.9 的安装包（约 41 MB）仍保留在 [v2.4.9](https://github.com/Blank2007/DroidExtend/releases/tag/v2.4.9)，需要时可直接装回

> 安装包只往你的用户目录里放文件，**不动系统**。之所以仍要一次管理员权限，
> 是因为程序运行时要往自己的目录里写 adb 的临时文件（装在 `Program Files` 下时普通权限写不进去）。
> 虚拟显示驱动是另一件事：由程序里「设置 → 设备 → 安装 / 修复驱动」单独装（见下面第 1 步）；3.1.0 起程序启动时已请求过一次管理员权限，装驱动不会再单独弹 UAC。

---

## 一、快速开始（三步）

### 1. 装虚拟显示器驱动（只需一次）

**装过安装包的话**：打开 DroidExtend，在启动时的 UAC 弹窗点一次“**是**”（之后整个运行期间不再弹 UAC）→ 点标题栏右边的 **≡** → 左侧 **设备** → **「安装 / 修复驱动」**。

**用免安装版的话**：双击 **DroidExtend.exe**，同样在启动时的 UAC 弹窗点一次“**是**”；管理员命令提示符下运行 **`安装虚拟显示器驱动.bat`** 也可以。

大约 10 秒后日志里出现 `device ROOT\DISPLAY\0001  status=OK` 就成功了。

装好之后，「设备」页「显示器」那一行会写出虚拟屏现在的模式（例如
`\\.\\DISPLAY24 · 2560 × 1700 @ 120 Hz`），主界面细节行里也是同一个名字。
如果驱动明明装好着、只是上次退出时按「退出时对虚拟屏 → 彻底关闭」把设备节点关掉了，
启动日志里会说一句，点同页的 **「安装 / 修复驱动」** 就会重新打开 —— 不用重装。
想把驱动整个从系统里去掉：**≡ → 设置 → 设备 → 「卸载驱动」**，
它删掉驱动包和设备节点，但保留 `C:\VirtualDisplayDriver` 里的分辨率表和你的全部设置。

> Windows 不允许任何程序凭空多出一块屏幕，必须装一个内核级的虚拟显示驱动（IDD）。
> 这里用的是开源的 **Virtual Display Driver 25.7.23**，已签名，本机实测通过，
> 不需要关闭安全启动、也不需要开启测试模式。

### 2. 手机插上数据线，打开 USB 调试

* 设置 → 关于手机 → 连点“版本号”7 次开启开发者选项
* 开发者选项 → 打开 **USB 调试** 和 **USB安装**
* 插上数据线，手机上弹出“允许 USB 调试吗？”→ 点**允许**

### 3. 双击 `DroidExtend.exe`

**装过安装包的话**，从开始菜单／桌面打开 DroidExtend 就行，不用管 exe 在哪。

在 3.0.0 里 `DroidExtend.exe` 就是 Rust GUI 宿主：显式带 `gui` 子命令启动；直接双击、带 `--minimized` 等启动参数时隐式进入 GUI。

在窗口里选好分辨率和帧率，点 **▶ 开始投屏**。
第一次会自动把 APK 装到手机上并启动，之后几秒手机就变成第二块屏幕了。

> 1.8.5 起，每次点「开始投屏」都会先比对手机上那个 App 的版本：手机上的旧了会问你要不要更新，
> 点「不更新」照样能投，只是两端新旧不同可能对不上。想每次都重装，勾上
> **≡ → 设置 → 设备 →「每次重新安装手机端 APK」**。同一页的「显示器」行写着这次流的是哪块屏，
> 主界面那行灰字里还有「采集显卡」，说明是哪块卡在抓画面、哪块在编码。

> `DroidExtend.exe` 是免安装的主程序；3.0.0 起它是单个 Rust 可执行文件，不再需要旁边的
> `_internal\` 运行库目录。`启动 DroidExtend.bat` 只是用 `DroidExtend.exe gui` 启动同一程序，
> 同样不需要 Python；万一 exe 被杀软拦了，双击它效果完全一样。

> ⚠️ **如果不用安装包，别把 exe 放在 AI 编码会话的工作区目录里运行。**
> 这类会话的沙箱会拦截「程序镜像位于工作区目录之下」的进程调用显示配置 API：
> 同一个探针程序放进工作区里返回 `CDS_TEST rc=-1 / SDC_VALIDATE rc=5`，
> 复制到工作区外的任意目录（例如 `C:\Temp\probe`）就返回 `rc=0 / rc=0`。
> 表现是日志里反复刷 `激活显示器 attach rc=-1`、
> `attach 未生效，改用扩展拓扑 rc=5`，最后状态变 `出错`。
> 安装包和手动复制的副本都在工作区之外，**没有这个问题**；
> 关掉 AI 会话之后这个限制也不存在了，放哪儿都能跑。
> （3.0.0 起宿主就是 `DroidExtend.exe` 本身，不再有位于工作区外的 Python 解释器；如果把这个 exe 放进 AI 会话的工作区目录里运行，同样可能撞上上面的限制，请把它放到工作区之外。）

---

## 二、界面说明

标题栏是 Windows 原生标题栏（拖动、吸附、跨屏、DPI 变化、右键系统菜单、最大化动画全是系统自己的行为），只有左侧的 **D** 徽标、`DroidExtend`、`安卓拓展屏`、版本号这几十像素是程序画上去的，右边的最小化 / 最大化 / 关闭和 **≡**（打开设置）是页面里的按钮。2.3.0 起菜单整个取消了 —— ≡ 打开的就是设置页本身，原来菜单里的东西全在左边那列导航里。

窗口就是普通 Windows 窗口：拖四边四角缩放、拖到屏幕边缘吸附、拖到顶端最大化、双击标题栏还原、Win+方向键、右键标题栏弹出系统菜单、最小化与还原动画，全部由系统处理（2.4.4 起恢复成原生）。圆角由 DWM 按系统风格裁切，窗口外圈那一像素描边跟着浅色 / 深色主题走。

2.4.2 起界面不再由 Tk 绘制，而是 HTML/CSS 交给 Windows 自带的 WebView2 渲染。原因是 Tk 那套自绘控件在这份设计上只能还原到八成，剩下两成（字重、间距、半透明、圆角抗锯齿）每一点都是补丁，换掉之后一次到位。

主窗口从上到下一屏到底，没有分割线，靠留白分五段：

1. **状态行**：绿点 + 状态（`就绪` / `已连接` / `投屏中`）+ 设备（例如 `24091RPADC · d1de99c4`，插拔线会自己刷新）；右侧四个实时指标 —— `采集 fps`、`发送 Mbps`、`手机 fps`、`上屏 ms`（最后一个是绿色）。3.3.0 起这四项按实际会话实时刷新（3.2.x 里曾一直显示 `-`），没在投屏时显示 `-`。
2. **画面**：分辨率 / 刷新率·帧率 / 码率 Mbps 三组下拉，改完立刻生效；选了「自定义」会在下面多出一行宽 × 高输入框。
3. **当前配置**（例如 `h264_nvenc · VBR · 2560x1600@120`）与 **开始投屏 / 停止**。
4. **一行灰字细节**：虚拟显示器路径（例如 `\.\DISPLAY24 · 2560 × 1600 @ 120 Hz · 右侧`）· 采集显卡（这次是哪块卡在抓画面，3.3.0 起实时显示，例如 `\.\DISPLAY1 · NVIDIA GeForce RTX 5070 Laptop GPU`）。「显示鼠标指针」「采集显卡」这类开关都在设置的「设备」页（采集显卡 3.3.0 起可切换）；光标周围的黑底由采集器自己认出来去掉，万一还有，去那一页的「诊断与工具」点**光标绘制检测**，它会写出一份 zip 报告（`<数据目录>\diagnostics\cursor-report-YYYYMMDD-HHMMSS.zip`，含 45 个光标形状、`report.txt`、`profile.json` 与最近 400 行日志），生成后自动打开所在目录，发回来就能查。
5. **日志卡**：复制 / 另存 / 清空 / 展开（展开后铺满整个窗口）。

点 ≡ 既不是弹菜单，也不是开第二个窗口，而是**内容区原地换页**：左侧八项导航（画面 / 编码与画质 / 设备 / 启动与退出 / 通知 / 外观 / 使用说明 / 关于），左上「←」、右上「完成」。窗口大小由你自己定，翻页时不会忽高忽矮 —— 内容比窗口多的页在右侧自己滚。

设置项按分组排：

| 项目 | 说明 |
| --- | --- |
| **模式** | `拓展屏`：新建一块虚拟屏，桌面变大；`镜像`：直接复制现有某块屏幕 |
| **分辨率 / 刷新率** | 虚拟屏的真实模式。**下拉里列的就是虚拟显示器驱动真有的那些模式**——驱动从 `vdd_settings.xml` 的每一行 `<resolution>` 建模式表（本机 11 档 × 30/60/90/120/144 Hz），表外的尺寸 Windows 会以 `DISP_CHANGE_BADMODE` 直接拒掉。也可自定义宽高 |
| **帧率 fps** | 编码帧率，24 ~ 144 可选。**实际用的是「你选的」和「手机屏幕刷新率」里较小的那个**：手机每秒只上屏 120 帧时，PC 发 144 只会积压成卡顿。1.7.0 起自动对齐，日志会写「编码帧率 144 → 120 fps」 |
| **码率上限 Mbps** | 编码码率上限，VBR 下是“天花板”而不是恒定值 |
| **码率控制** | `VBR`（质量优先，静止桌面几乎不占带宽）／`CBR`（恒定码率，剧烈运动画面更稳） |
| **画质 Q** | 越小画质越好、码率越高。默认 `20`，`18~20` 基本视觉无损，`24` 以上能看出块效应。120 fps 下想再锐一点可以试 `17`（实测码率 15.8 → 20.1 Mbps，延迟不变） |
| **编码器** | **逐个实测过**才列出来。本机可用：`h264_nvenc` / `hevc_nvenc` / `av1_nvenc`（NVIDIA）、`h264_amf` / `hevc_amf`（AMD 核显）、`libx264` / `libx265`（纯 CPU 兜底）。编译进去了但这台机器跑不起来的（本机是 `*_qsv` 和 `av1_amf`）会被从菜单里去掉并在日志里说明 |
| **采集** | `auto` 先试**原生低延迟**（程序自带的 `tools\native\DroidCapture.exe`，桌面复制 API 零拷贝进 NVENC，不需要 ffmpeg），不可用再退 ddagrab，最后 gdigrab。2.0.0 起默认走原生，而且**原生采集自己画鼠标指针**：桌面复制交来的光标形状被当作视频处理器的第二路输入、按 alpha 流合成进同一次 blit，不额外拷帧，位置、形状、透明边缘都和桌面上一致，所以勾不勾「显示鼠标指针」都能走原生。2.1.0 起原生采集同时支持 H.264 与 HEVC：编码器选 `hevc_nvenc`，采集器就用 HEVC 编码，手机端从握手里的编码器名自动换解码器（HEVC 的关键帧类型与 VPS/SPS/PPS 参数集都已处理）
| **采集显卡** | 3.3.0 起可选：`自动（推荐）` 或指定某张显卡（下拉列出探测到的每张采集卡）。双显卡机器（例如 RTX 5070 + AMD 610M）上旧版 ddagrab 只看得到一张卡、且两张卡都有同尺寸输出时会回退 gdigrab；1.8.5 起会把每张卡的输出都探一遍，3.3.0 起可手动指定用哪张卡抓画面（下次开始投屏生效；启动日志写「采集显卡: 显卡0 "NVIDIA …"（输出 #1） ／ 编码: NVIDIA 显卡的 NVENC」） |
| **APK 版本（只读）** | 手机上的 App 与随包 APK 比 versionCode，手机端旧了会弹一次确认（见上一节） |
| **屏幕位置** | 虚拟屏摆在主屏的右／左／上／下 |
| **测一下数据线速度** | 实测这根线能跑多少 Mbps（约 6 秒：`adb reverse tcp:27199` + 手机 `toybox nc` 回传统计），并自动把码率上限压到安全值（建议上限 = 链路 Mbps × 0.75，当前码率上限更高时自动下调并保存）。先停流测更准，投屏中测结果会偏低；需要手机上有 `toybox nc` |
| **停止** | 停流，并**把虚拟屏从系统里摘掉**（见下） |

状态行实时显示：`采集 120 fps · 发送 15.3 Mbps · 手机 收 120 fps / 显示 120 fps · 15 ms`，日志卡里同时记录每一轮的开始、连接、采集与统计。

### 触摸控制

手机上的画面**可以直接摸**，触点、滑动、滚轮都会注进 Windows 的真实鼠标：

| 手势 | 效果 |
| --- | --- |
| 单指点击 | 左键点击 |
| 单指连点两下 | 左键双击 |
| 单指拖动 | 左键拖拽（要先越过触摸死区，见下） |
| 单指长按 0.5 秒 | 右键点击 |
| 双指上下滑 | 滚轮 |
| 双指快速轻点 | 右键点击 |

**双击**：Windows 只肯把「两次落点落在同一个 4×4 像素框里」的点击当成双击，那是个给
鼠标定的数字 —— 指尖永远做不到。所以主机侧会把第二下**缝合到第一下的坐标上**（时间窗取
系统的双击时间，默认 0.5 秒；容差约 58 px），手机端也在**按下的那个点**抬手而不是手指
漂移之后的位置。连点三下同样有效。

**触摸死区**：手指落下时总会有几个像素的抖动，如果不理会，**每一次点击都会变成一次
微小拖动**。所以单指移动要先超过系统自己的触摸阈值，才会被当成拖动 —— 在那之前一个
移动事件都不发。长按的 0.5 秒里如果手指动了，长按会被取消，变成拖动。

**拖动按帧率节流**：位置更新最快每 16 ms（60 fps 的一帧）一条，比采集还快的位移动人
看不见；中间那些过时的位置会被丢掉，**只发最新的一个**（主机侧同样只注入最新的一个）。
而按下、抬起、右键、滚动这些**事件一个都不会少**。

走的是**第二条 adb reverse 隧道**（`tcp:27184`），和视频互不干扰。手机端把触点按画面宽高比归一化后
发 9 字节记录过去，主机侧用 `SendInput` 以**整块虚拟桌面的绝对坐标**注入 —— 所以触点落在虚拟屏上，
Windows 就当是那块屏上的真实鼠标。

3.3.0 起只有勾选了「手机触摸控制电脑」时才保留 `tcp:27184` 这条 reverse 隧道：取消勾选会把它移除，重新勾选会重建。
之前关闭触摸时隧道还在、主机却不再监听，手机上点按会让 `InputClient` 反复重连并拖住 USB 约 2 秒，
视频跟着卡约 1 秒（日志里的 `behind`）；现在关闭期间点按不入队、重新开启后也不会补发旧点击。

3.0.0 起，这条隧道和注入服务由 Rust 的 `dx-input` 接管：默认认证模式 `compat`（旧 2.4.9 的手机端 APK 也能连），`strict` 只接受带挑战-响应认证的新客户端（旧 2.4.9 APK 的触摸会被拒绝并记日志），`off` 关闭认证；手势规则和 2.4.9 相同。

> 坐标是相对**整块虚拟桌面**归一化的，所以程序启动时就设置了 per-monitor DPI 感知；
> 如果你把 Windows 缩放改到 125% 以上，触点依然对得上。

> 不想让手机控制电脑？右边那栏有一个 **「手机触摸控制电脑」** 的勾（1.9.0 起），投屏中随时取消、随时勾回来：
> 取消只关掉触摸隧道（3.3.0 起连同 `tcp:27184` 的 reverse 一起撤掉），画面照旧、不重连、不中断，
> 在手机上点按也不会再让画面卡约 1 秒（关闭期间的点按不会生效，重新开启后也不会补发）。

### 开机后自动开始投屏

把「开机自动启动」和「开机后自动开始投屏」两个勾都勾上（勾后者会自动勾上前者），电脑登录后程序会自己
在后台起来，然后开始等手机：

* **最多等多久可以自己选**：30 秒 / 60 秒 / 2 分钟 / 5 分钟 / 一直等，默认 **60 秒**
* 等到就自己开始投屏，并顺手点亮手机屏幕（设了锁屏密码的话画面仍是黑的，得自己解锁）
* 等不到、或者哪一步出错，会发一条 **Windows 系统通知**（有托盘图标时用托盘气泡），不再只是一个没人看见的弹框

等手机的时候 **虚拟屏不会先挂到桌面上**（2.1.1 起）：先 `adb devices` 确认手机在，再去开屏。
手机没插着的那几分钟里，桌面不会每五秒多出一块屏再消失，鼠标也不会被推到副屏那一侧。

任何时候手动点 `开始投屏` 或 `停止`，它就退开不再等。那一轮没等到（比如只给 60 秒），之后照常手动开始。

### 通知（Windows 通知中心，1.9.1 起）

设置的 **通知** 页里是一个总开关加七类分开勾：

* 投屏已经开始（开机自动投屏那次）
* 我手动点「开始投屏」时也通知（**默认关** —— 自己刚点的按钮再弹一条，多数人嫌吵）
* 投屏失败或者中途断了
* 驱动安装 / 启用 / 卸载
* 有新的程序版本
* 手机端 App 需要更新
* 其它提示（等着手机、测速之类）

默认除「手动点开始也通知」之外都是开的。窗口最小化到托盘时通知照常弹，
所以「开机自动投屏」那种人不在电脑前的场景，结果会自己找上门来。
同一页的 **「发一条测试通知」** 可以立刻验证通不通；发不出来最常见的原因是
Windows 设置里关掉了本程序的通知、或者开着「专注助手」——
同一页里有 **「Windows 通知设置…」** 的快捷入口。

### 屏幕方向、设置按钮与自动退出（手机端）

手机端「显示设置」里这几项是给平板和日常使用准备的（1.8.6 / 3.3.0 起）：

* **屏幕方向**：跟随平板 / 一直横屏 / 一直竖屏。平板默认「跟随平板」，手机默认
  「一直横屏」（竖着拿时 16:9 的画面会缩成屏幕高度的三分之一，比横着看难受）。
  竖屏时主机端也按竖的方向做虚拟屏（例如 2136×3200），桌面右侧多出的是一块
  **竖着的屏**，不是把横向画面转 90 度；画面整幅显示、留黑边，因为按铺满放大
  只会剩下中间一根竖条。**正在投屏时转屏，主机不会自己跟过去**，只在日志里提示一句「点『停止』再『开始投屏』」，
  停一次再开始就按新的方向重排（约 3 秒）；驱动没声明过的竖屏尺寸会自动加进去并重启一次驱动，约 4–7 秒（实测 6.1 秒）。
* **设置按钮大小**：小 / 中 / 大 / 特大，默认中。以前它「很难点开」不是按钮太小，
  而是程序量的是手指到按钮中心的距离 —— 手指落在按钮边缘抖一下就会被当成拖动。
  现在量的是手指离开按下点多远。旁边还有「把按钮放回右上角」。
* **断开连接或停止投屏后 5 秒自动退出**（3.3.0 起，默认开启）：电脑停止投屏或连接
  断开 5 秒后，手机 App 自动退出回到桌面，不用再手动关；想留在 App 里就把它关掉。
  从未连接成功时不会自动退出（避免打开 App 还没连上就被关掉）。

### 停止之后虚拟屏会消失

按 `停止`（或关掉窗口后选「直接退出」；选「最小化到托盘」时投屏不会断、屏也不动）时，程序会把虚拟屏**从桌面上摘掉**：Windows 显示设置里不再有那一块屏，
桌面宽度也从 4480 恢复成 2560。

> 这是早期版本最烦人的一点 —— 旧代码只是把虚拟屏"恢复成原来的分辨率"，于是屏幕永远挂在系统里。
> 现在走的是 `SetDisplayConfig(SDC_USE_SUPPLIED_DISPLAY_CONFIG)`，只摘掉虚拟屏那一条路径，
> 只花 0.3–0.7 秒，而且**不动驱动**——所以再点「开始投屏」不用重新启用设备（1.8.0 起约 3 秒就能出画面）。
> 完全退出程序时才会按设置里那一档去收驱动，那段在窗口消失之后的后台里做。
> **不会碰你的真实外接显示器**。驱动本身还在，下次点 `开始投屏` 会自动接回来。

### 设置和日志放在哪

两个文件永远待在**同一个目录**里：

* `settings.json` —— 你调好的分辨率 / 帧率 / 码率 / 模式 / 屏幕位置 / 窗口大小
* `DroidExtend.log` —— 运行日志（界面日志区里那些行，同一个文件里也有；超过 2 MB 自动滚成 `.1`）。3.1.0 起默认和 2.x 一样简洁：只留用户关心的行，用本地时间、不带 `[INFO]`/`[DEBUG]` 之类级别标签，隐藏 `[native]` 调试与鼠标绘制细节；想看全部诊断就在 `≡ → 设置 → 启动与退出 → 日志` 勾选「完整日志（包含诊断和鼠标绘制细节）」（即 `settings.json` 的 `logVerbose`）

默认就是**程序所在目录**——用安装包装的话，就是你安装时选的那个目录。
`≡ → 设置 → 关于 → 目录` 里有两个按钮：「打开程序目录」「打开配置目录」，直接在资源管理器里打开。日志卡右上角还有「复制」「另存」「清空」「展开 —— 展开后铺满整个窗口」。

> 程序目录写不进去时（比如装到了 `Program Files`）会自动回落到 `%LOCALAPPDATA%\DroidExtend`，
> 记下选择的是这个目录下的 `data_dir.txt`。
> 1.4.0 之前的设置放在 `%USERPROFILE%\.droidextend\settings.json`，第一次启动会自动搬过来。

---

## 三、性能与调优（实测数据）

本机（RTX 5070 Laptop + Redmi 24091RPADC，Android 16，1920×1080@60）实测：

```
采集 ddagrab（1.5～1.9 的路径）→ h264_nvenc → adb reverse → 手机 MediaCodec 硬解
server: sent 1482 帧  dropped 0  bytes 7,614,539
手机:   Qin 304  Render 303  Drop 0  Avg 16ms/frame     ← 全部帧都渲染出来了
```

**关键瓶颈是数据线，不是软件。** 用 `测一下数据线速度` 量一下（量的时候最好先停流，
探测和视频会抢同一条线）：

* 同一台手机，换线／换口的差别极大，本机实测过三个阶段：
  * 一根只充电级别的线 → 协商成 **USB 1.1 全速，实测 13.7 Mbps**，1080p60 会被压得很糊；
  * 换成正常数据线 → **实测 154.2 / 147.3 Mbps**；
  * 再换到快口 → **实测 597 Mbps**（用不可压缩的随机数据，手机自己回报收到 56.0 MB / 0.79s）。
    71 MB/s 已超过 USB 2.0 的理论上限 60 MB/s，说明这条线是 USB 3 级别。
* 测速的可信度：程序让**手机自己回报实际收到的字节数**，并且用「总字节 ÷ 总耗时（发送 + 排空）」算速率，
  所以 buffer 骗不了它。反过来看：`adb push` 的数字**不能**当链路速度（全零文件会被压缩，
  它报过 1265 MB/s）；`adb exec-out dd` 也只有 13 MB/s 左右，那是 shell 协议本身的天花板。
* 默认码率上限 **40 Mbps** 是按普通好线定的。它是 VBR 的天花板而不是恒定值——
  静止桌面只跑 1~2 Mbps，只有全屏运动才会去吃这个预算。
* 链路够快时可以直接把上限拉到 80~120 Mbps；实测 1080p60 满屏运动在 `画质 Q=20` 下
  也只花了 2.3~2.7 Mbps（该内容太简单），所以**画质主要由 Q 决定，码率上限只是保险丝**。
* 如果你还在用慢线，程序测速后会自动把上限压到安全值；也可以手动降到 8~10 Mbps。

其它调优建议：

* **优先用 `h264_nvenc`**：ddagrab 的 D3D11 硬件帧能直接喂进编码器，CPU 占用接近 0。
* **画面撕裂/掉帧**：把帧率降到 30，或把码率上限降到链路实测值的 60%。
* **手机不发烫**：分辨率和帧率是主要因素，1080p60 长时间跑手机会温热，正常。
* **第一次黑屏一下**：ddagrab 每路流的第 0 帧是纯黑帧，程序已经在编码前丢掉它。

### 延迟（实测）

手机端每 2 秒把「收到多少帧 / 显示出多少帧 / 延迟」回报主机（1.8.4 起），主机日志在数值真的变了的时候
才写一行（1.8.6 起：帧率变 25% 以上、延迟差 50 ms 以上，两行至少隔 10 秒），形如 `采集 120 fps · 发送 19.8 Mbps · 手机 收 121 fps / 显示 122 fps · 20 ms`。这个数是手机自己算的「主机发出 → 真的上屏」（1.9.3 起的口径；以前只量到「手机收到」，所以看着小得多）。想知道是主机没发、
手机没收到、还是解了没显示，看这一行就够了。手机自己也会打印一行
`perf fps=… latency_avg_ms=… latency_max_ms=… net_ms=… dec_ms=…`（`adb logcat -s DroidExtend:I`，1.8.6 起每 10 秒一行，
开始丢帧时立刻补一行），
时间戳由主机在抓帧时打上，手机用握手时的时钟差换算。1.9.3 起量的是**从主机发出到真的上屏**，
并拆成两段：`net_ms` 是「主机发出 → 手机收到」，`dec_ms` 是「手机收到 → 上屏」。本机实测：

```
2.1.1 latency_p50_ms 15      latency_p90_ms 18~20  latency_max 45~55  net_ms 0~2  dec_ms 11~18
2.0.0 latency_p50_ms 13      latency_p90_ms 23~37  latency_max 43~56  net_ms 0~2  dec_ms 12~16
2.1.0 latency_p50_ms 13~15   latency_p90_ms 17~19  latency_max 46~55  net_ms 0~2  dec_ms 10~16
1.9.3  latency_avg_ms 17~31   latency_max 44~61   net_ms 0~12   dec_ms 14~26
1.5.x  latency_avg_ms  5~11   latency_max 26~45   （旧口径：只到「手机收到」）
```

差在哪：`capture.py` 原本用 `p.stdout.read(65536)` 抽 ffmpeg 的输出。Python 的 `BufferedReader`
会一直读到填满 64 KB 才返回，实测**平均每 200.0 ms 才交一次 64 KB**（换成 `os.read` 后是每 13.7 ms 交 4.6 KB）——
也就是说画面先在缓冲里干等约 100 ms 才进编码队列，手机那边则表现为「攒一批再一起渲染」
（logcat 里的 `Render time interval reaches 154~258ms` 就是这个）。
现在改成 `os.read(p.stdout.fileno(), 65536)`，有数据立刻拿走。（2.x 的主机用 Python 实现；3.0.0 起主机换成 Rust，采集链在 `dx-media` 中按同样的行为实现，旧 `host/capture.py` 已随阶段 10 移除。）

### 卡顿怎么排查 & 显卡占用为什么偏高

**先定位卡在哪一段。** 打开手机上的「状态浮窗」，它会实时显示 `fps` 和 `latency`：

* `fps` 低、`latency` 正常 → **数据线**带宽不够。点电脑端的「测一下数据线速度」（3.2.0 起可用；测速约 6 秒，投屏中测结果会偏低，也可以换线直接对比，或先用状态浮窗里的 Mbps 判断），
  低于 40 Mbps 就先换线（实测同一台手机换线能差 40 倍：13.7 Mbps ↔ 597 Mbps）。
* `fps` 正常、`latency` 高（2.1.1 起正常是 p50 15 ms / p90 18–20 ms；如果数字在一场里**一路往上走**而不是绕着某个值跳，那是解码器输入队列满出来的积压，2.1.1 已经修掉，还遇到就贴 logcat）→ 编码或解码在排队。换一个更轻的编码器
  （本机最快的是 `h264_nvenc`），或者把帧率降到 30。
* 两个数字都正常，画面还是一顿一顿 → 手机在省电降频，见下面「手机侧」。
* 连电脑上鼠标都开始飘 → 显卡被别人占满了，见下一条。
* 双显卡机器（比如 NVIDIA + AMD 核显）采集帧率上不去、或者日志里采集显卡不是你以为的那张 → 到 `≡ → 设置 → 设备 → 采集显卡` 手动指定（3.3.0 起）。「自动」会在原生采集器（NVIDIA NVENC）可用时优先它，否则用 ddagrab 并尽量挑虚拟屏所在的那张卡；指定后下次开始投屏生效，主界面灰字细节行会显示实际在用的采集显卡。
* 没开触摸反控时点一下手机画面，视频卡约 1 秒（日志出现 `behind`）→ 3.3.0 已修：关闭「手机触摸控制电脑」时会撤掉 `tcp:27184` 的 reverse 隧道，手机端不再反复重连拖住 USB；如果还遇到，确认程序是 3.3.0 且触摸开关确实处于关闭状态。

**显卡占用偏高是正常的，而且和虚拟屏直接相关。** 虚拟屏不是一块真的屏幕，
但 Windows 的桌面合成器（DWM）会老老实实把它当成一块屏去合成——屏幕越大、刷新率越高，
每帧要合成的像素就越多。再加上 `ddagrab`（桌面复制）要从 GPU 里取帧、编码器再从 GPU 读一遍，
这几步都落在显卡上。所以任务管理器里看到 GPU 有百分之几到十几的常驻占用，是设计使然而不是 bug。
**因为虚拟屏的缘故，显卡占用可能会比你平时高。**

* 想让占用降下来：**优先降分辨率，其次降刷新率**——这两项是乘算的。
* 显卡占用真的接近打满时，虚拟屏会开始掉帧。这时候换编码器没用，只能降像素量。
* `h264_nvenc` / `hevc_nvenc` / `av1_nvenc` 用的是显卡上的独立编码单元（NVENC），
  它们不和 3D 渲染抢算力；实在担心影响游戏，就选这三个，别选 `libx264`（那是纯 CPU 编码）。
* 顺便：虚拟屏的刷新率不必和主屏一致。主屏 300 Hz、虚拟屏 60 Hz 是允许的，而且更省。
* 别用「扩展这些显示器」之外的第三方工具去改虚拟屏的位置——本程序自己会记住位置，
  外部工具改完它下次启动会覆盖回去。

**手机侧**：如果手机一温热就开始掉帧，多半是系统在降频。插着线充电时发热会更快，可以：

* 把帧率降到 30（多数场景肉眼区别不大）；
* 把分辨率降到 720p；
* 在手机系统设置里对本程序关掉省电限制（程序设置面板里有一键跳转）。

**关于「换了分辨率但没生效」**：现在改分辨率 / 刷新率 / 位置会**立刻应用**到正在运行的虚拟屏，
不用停掉重开。程序最多重试 4 次，并且**以实际生效的模式为准**判断成功——Windows 在切换显示模式
前后会短暂锁住显示配置，偶尔前两次会失败，这属于正常现象。如果怎么都不生效，
先确认没有勾选「跟随手机分辨率」，那个选项会覆盖你自己的选择。

**为什么以前「选了个分辨率却什么都没发生」**：虚拟显示器驱动的模式表不是随便什么尺寸都收的，
它只把 `vdd_settings.xml` 里每一行 `<resolution>` 交叉每一档刷新率乘成一张平表。表外的尺寸
`ChangeDisplaySettingsEx` 会直接回 `DISP_CHANGE_BADMODE`（-2），画面一动不动——而旧版的下拉
列了 22 个写死的尺寸，其中 11 个驱动根本没有对应的模式行。现在下拉里的每一项都来自驱动自己的
表，表外的尺寸不会出现在菜单里；万一请求还是落空，日志会写明驱动给不出，并且**不再白等 9 秒、
也不再把为了一个不存在的模式把画面重启一遍**。驱动的模式表还有空位的话，程序会把缺的那个尺寸
写进 `vdd_settings.xml`，并告诉你重装一次驱动（或重启）之后就能用。

**不想用的时候，那块多出来的屏能不能当作不存在？** 能，而且是默认行为。设置里的「不用时」
有两档：**彻底关闭**（默认）会在**完全退出程序时**把驱动的设备节点禁用掉——开机不会有这块屏，
ToDesk / 向日葵这类远程软件也枚举不到它。程序本身已经以管理员身份运行，所以这一步不需要额外授权。
另一档**只移出桌面**不碰驱动、不弹授权，屏仍然在系统里，只是不在桌面上。两档都只影响**退出时**：
平时的「停止」只把屏从桌面上摘掉，不碰驱动，所以再点开始投屏只要三秒左右。
`≡ → 设置 → 设备 → 诊断与工具` 里还有一项「彻底关闭虚拟屏」，想现在就关掉的话点它。注意**不能靠把驱动设置里的
`<count>` 写成 0** 来实现：MttVDD 把 0 当成非法值（`Monitor Count is not valid`），照样建一块屏。如果退出时选了「彻底关闭」，跨重启后自动投屏 / 启用虚拟屏失败（3.1.0–3.2.1 的 `pnputil`-only 回归：被禁用的节点上 `pnputil /enable-device` 返回退出码 1167，并伴随「Microsoft PnP 工具」乱码 / 截断提示），3.2.2 已修复：`pnputil` 失败时自动回退到隐藏窗口的 PowerShell `Enable-PnpDevice`，**无需改设置**，照常保持「彻底关闭」即可。

**数据都放在哪？** 1.6.6 起，设置和日志都放在**程序目录**里：`settings.json`、
`DroidExtend.log`、下载的更新包（`updates\`）、更新脚本和提权用的临时脚本（`tmp\`）、光标绘制检测的报告（`diagnostics\`，3.2.0 起）。
程序目录写不进去时（比如装到了 `Program Files`）回落到 `%LOCALAPPDATA%\DroidExtend`。
除此之外还有两样东西会落到程序目录之外，都是运行库自己的需要，不装用户数据：
`%TEMP%\DroidExtend-boot.log`（启动阶段的调试日志，每次启动覆盖；路径由 `dx-core` 的 `paths.rs` 决定，优先数据目录的 `logs\boot.log`，其次临时目录的 `DroidExtend-boot.log`）、
以及 WebView2 自己的缓存（放在系统临时目录，进程退出即清）。2.4.9 及更早的 Python 宿主还会写
`%LOCALAPPDATA%\DroidExtend\clr\`（.NET / pywebview 的 CLR 加载目录，3.0.0 起 Rust 宿主不再创建它）。
1.6.5 及更早的版本会把这些散在 `%TEMP%` 和 `%LOCALAPPDATA%` 里，升级时旧数据会自动搬回来。

**卸载的时候程序还在托盘里跑怎么办？** 1.6.6 起安装和卸载都会先强制关掉 `DroidExtend.exe`
**和它自己拉起来的 adb 守护进程**（最多重试 8 次）再动文件，卸载完还会有一个分离的小脚本把整个
目录再扫一遍。1.6.5 及更早的版本不会，所以卸载完目录里可能还剩几个删不掉的文件
（`tools` 下的 adb 相关文件最典型）——重启之后手动删掉就行。

**点 × 之后窗口去哪？** 第一次点 × 会问你一次：「最小化到托盘」（程序继续在后台跑，投屏不断）
还是「直接退出」，旁边有「不再提醒（记住这次的选择）」。选过之后就不再问。想改回来走
**≡ → 设置 → 启动与退出 →「关闭窗口」**，随时可以切回「每次问我」；收进托盘之后点托盘图标里的
「显示主窗口」就回来了（重复启动程序也只会把已有窗口叫到前面，不会开第二份）。3.2.1 起这个唤醒走命名事件 `Local\DroidExtend.Activate`：主实例以管理员运行时，点快捷方式启动的非管理员第二实例也能把托盘里的窗口叫回前台，不触发 UAC，也不会再被 UIPI 拦下；托盘图标本身也是 **D** 图标。这个勾选框以前常驻在主界面上，
1.6.8 起撤掉了——点 × 之后窗口去哪，不该由一个勾选框悄悄决定。

**浮窗上的 fps 是我的手机刷新率吗？** 不是。那个数是**流帧率**（电脑发了多少帧、手机解出来多少帧），
1.6.8 起后面会再跟一句「（屏 120 Hz）」——那才是屏幕自己的刷新率。60 fps 的视频在 120 Hz 屏上
显示是正常的。

---

## 四、目录结构

```
droid-extend/
├─ DroidExtend.exe                ← 安装后的 Rust GUI 宿主（由 dist\dx-app-<版本>.exe 改名而来），平时就双击这个
├─ 启动 DroidExtend.bat           ← 用 DroidExtend.exe gui 启动同一程序（不再需要 Python）
├─ 安装虚拟显示器驱动.bat         ← 首次运行一次（需要管理员）
├─ 构建手机端 APK.bat             ← 改了手机端 Java 代码才需要（UTF-8 无 BOM + `chcp 65001` 包装，调用 cargo xtask build apk）
├─ dist/
│   ├─ DroidExtend.apk           ← 手机端安装包（约 160 KB）
│   ├─ dx-app-<版本>.exe         ← Rust 宿主（免安装单文件；安装包把它装成 DroidExtend.exe）
│   ├─ DroidExtend-Setup-<版本号>.exe ← Windows 安装程序（约 28 MB）
│   └─ DroidExtend-Setup-2.4.9.exe ← 旧 Python 宿主安装包（保留，可回退）
├─ rust/                          ← Windows 端（Rust workspace，3.0.0 起默认宿主）
│   ├─ dx-app/                   CLI 与 GUI 入口（`gui`、`input`、`device`、`display`、`media`、`session` 等子命令）
│   ├─ dx-shell/                 tao + wry 窗口、托盘、单实例、Bridge；web/ 是内嵌界面资源（app.js · index.html · style.css）
│   ├─ dx-session/               一次投屏会话：显示 → 采集 → 编码 → USB → 手机，含触摸服务编排
│   ├─ dx-media/                 采集与编码编排（DroidCapture.exe / ffmpeg 子进程、队列、丢帧与恢复）
│   ├─ dx-input/                 触摸注入服务（认证、手势、SendInput、桌面坐标映射）
│   ├─ dx-display/               显示控制、虚拟显示驱动生命周期与修复
│   ├─ dx-device/                ADB 管理、APK 安装 / 版本校验、USB 链路诊断
│   ├─ dx-protocol/              协议帧、触摸记录与时钟辅助
│   ├─ dx-update/                程序内更新：GitHub Release 查询、更新包校验、下载与隐藏安装（3.2.0 起完整实现）
│   ├─ dx-core/                  配置、路径、日志、版本等公共基础
│   └─ xtask/                    工作区自动化（check、verify-version、hash、build apk|exe|installer|all、set-version、bump、release、auto-release）
├─ android/                       ← 手机端（纯 Java，无 Gradle）
│   ├─ src/com/droidextend/MainActivity.java
│   ├─ src/com/droidextend/StreamClient.java
│   ├─ src/com/droidextend/VideoDecoder.java
│   ├─ src/com/droidextend/InputClient.java
│   ├─ src/com/droidextend/InputQueue.java   触摸事件队列（2.4.6 起：滑动手势只留最新位置）
│   ├─ src/com/droidextend/HudView.java      状态浮窗 + 可拖动的设置按钮（全手绘）
│   ├─ src/com/droidextend/Stats.java        一帧的统计数字
│   ├─ src/com/droidextend/AppLog.java       日志开关与落盘
│   ├─ src/com/droidextend/Prefs.java        开关、按钮大小与位置、屏幕方向
│   ├─ AndroidManifest.xml
│   └─ test/                     3 个 JVM 单元测试（InputQueue / TouchAuth / TouchMath）
├─ tools/                         ← 随包工具链、驱动脚本与安装器脚本
│   ├─ installer/DroidExtend.iss ← 安装程序的 Inno Setup 脚本
│   ├─ platform-tools/adb.exe
│   ├─ ffmpeg/bin/ffmpeg.exe
│   ├─ native/DroidCapture.exe    ← 2.0.0 起默认的采集器（源码 DroidCapture.cpp 就在同目录）
│   ├─ sdk/                      Android build-tools 34.0.0 + platform 34
│   ├─ vdd/                      Virtual Display Driver 驱动文件 + nefcon
│   └─ vdd_install.ps1           驱动安装脚本（管理员）
├─ assets/                        ← 介绍图（中英各一版：SVG 源 + PNG 位图）
├─ README.md                      ← 这份（中文）
├─ README.en.md                   ← 英文版 README
├─ 开发日志.md                    ← 开发过程与踩坑记录（中文）
├─ CHANGELOG.en.md                ← 上面那份的英文版
├─ AGENTS.md                      ← 给下一个改这个仓库的人／AI 的须知
├─ 第三方组件许可.txt             ← 随安装包一起分发的许可声明
├─ DroidExtend-光标诊断.zip       ← 光标显示异常时给用户跑的小工具（独立于程序）
└─ tests/                        ← 只保留 fixtures（协议向量与 2.4.9 设置样本，供 Rust 测试使用；Python 测试已随阶段 11 移除，Rust 测试在 rust/ 下 cargo test）
```

---

## 五、它是怎么工作的

```
┌────────────── Windows ──────────────┐         ┌──── Android ────┐
│ 虚拟显示驱动 (IDD) → 第二块屏幕       │         │                 │
│        ↓ 桌面复制 API (原生)         │         │  SurfaceView    │
│   DroidCapture / ffmpeg + NVENC       │         │      ↑          │
│        ↓ 访问单元 (Annex-B)          │  USB    │  MediaCodec     │
│   TCP 127.0.0.1:27183 ───────────────┼────────→│  硬件解码        │
│   TCP 127.0.0.1:27184 ←──────────────┼─────────│  触摸事件        │
└──────────────────────────────────────┘ adb     └─────────────────┘
                                      reverse
```

（2.x 由 `host/*.py` 实现；3.0.0 起由 `rust/` 下按同样职责拆分的 Rust crate 实现，下面按现在的实现说明。）

1. **`dx-display`** 用 Windows CCD API 把虚拟屏激活并摆到主屏旁边，
   再用 `ChangeDisplaySettingsEx` 设成你选的分辨率/刷新率；停止时用
   `SetDisplayConfig(SDC_USE_SUPPLIED_DISPLAY_CONFIG)` 只摘掉虚拟屏那一条路径。
2. **`dx-media`** 默认用自带的 `tools\native\DroidCapture.exe` 抓那一块矩形：桌面复制拿到的 D3D11 纹理
   经视频处理器转成 NV12 直接进 NVENC，全程零拷贝，也不需要 ffmpeg（这是 2.0.0 起的默认路径）。
   没有 NVIDIA 卡或 H.264 时退回 ffmpeg 的 ddagrab——同样是零拷贝进 NVENC，也同样是先探测
   `output_idx` 到显示器的映射、并丢掉首帧黑帧。
   读 ffmpeg 输出用 `os.read()` 而不是 `read()`，避免 64 KB 缓冲把延迟抬到 ~100 ms（2.x 的教训；Rust 侧的采集链在 `dx-media` 里）。
   ddagrab 只认 DXGI **输出索引**（不认设备名，也没有桌面坐标选项），而分辨率**不是身份**：
   `1920x1080` 既是全世界最常见的笔记本屏，也是虚拟屏的默认值。所以当有多个输出尺寸相同时，
   程序会用 gdigrab 抓虚拟屏所在的桌面矩形、和每个候选输出的缩略图逐像素比对，只有真的那块屏
   才对得上；**比不出来就用 gdigrab 按桌面偏移抓（慢一点，但永远是对的），绝不猜 0 号输出**
   ——猜错的后果就是把笔记本自己的屏幕推给手机。3.3.0 起可在 `≡ → 设置 → 设备 → 采集显卡` 指定采集卡（`capture_gpu` 设置，空为自动）：指定后会按显卡过滤 native / ddagrab 的输出，不再在两卡都有同尺寸输出时回退 gdigrab；若指定的卡没有任何可用输出，会直接报错并提示换卡，而不是悄悄换别的卡。
3. 编码出来的裸 H.264 被按访问单元切开，经 **`adb reverse tcp:27183`** 建立的隧道
   送到手机（**`dx-session`** 建立隧道、**`dx-protocol`** 切帧，手机连的是它自己的 `127.0.0.1:27183`，
   所以**完全走 USB，不需要 Wi-Fi**）。
   每帧前面带一个主机时间戳，手机据此算出端到端延迟并显示出来。
4. 手机端 **`VideoDecoder.java`** 从码流里自己抓 SPS/PPS 配置 MediaCodec，
   硬解后直接渲染到 `SurfaceView`。1.9.3 起不再「积压就跳到下一个关键帧」—— 丢一个 P 帧会让后面
   全花；现在是读慢了就让 TCP 窗口把压力一路顶回主机，由采集端在编码之前丢帧。
5. 触摸事件反向走 **`tcp:27184`**：手机按画面宽高比归一化坐标 → 主机 **`dx-input`**
   用 `SendInput` 以整块虚拟桌面的绝对坐标注入成真实鼠标。服务端先做触摸认证（`AUTH=7` 挑战 / 响应，
   模式 `compat` / `strict` / `off`，默认 `compat`），再走 9 字节触摸记录与手势状态机（点击 / 双击 / 拖动 / 长按右键 / 双指滚动）。
   3.3.0 起这条隧道**只在勾选「手机触摸控制电脑」时存在**：关闭触摸会移除 `tcp:27184` 的 reverse 映射，重新开启时重建；
   这样关闭期间点按手机画面不会让 `InputClient` 反复重连拖住 USB、视频不再卡约 1 秒。

---

## 六、常见问题

**Q：装了 **v1.4.0 或更早**的版本，点「安装 / 修复驱动」没反应？**
A：这是个已修复的 bug（[issue #1](https://github.com/Blank2007/DroidExtend/issues/1)，
感谢 [@Bai-2008](https://github.com/Bai-2008) 报告）：v1.1.0–v1.4.0 的驱动安装脚本里
写死了开发机的路径，对所有用户都失效，而且失败信息被提权子进程吞掉了，界面上看不出任何东西。
**升到 v1.4.1 即可。** 验证方法：装完驱动后在「设备管理器 → 显示适配器」里
应该能看到 `MttVDD`；日志里（`≡ → 设置 → 关于 → 打开配置目录`）也不该再出现
`source missing`。手动兜底的办法是右键 `安装虚拟显示器驱动.bat` →「以管理员身份运行」，
它和按钮走的是同一个脚本。

**Q：驱动装好了，设备管理器里 `MttVDD` 也在，但一点「开始投屏」就报
「虚拟显示器无法激活（未上桌面）」？**
A：这是 **v1.5.0 及更早版本**的 bug，已经修好了。原因是驱动**随包发出去的
`vdd_settings.xml` 里模式组合太多**：驱动会把「每条分辨率 × 每档刷新率」乘成一张平表交给
Windows，而这张表有固定大小的缓冲区；我们那份是 22 × 5 = 110 种组合，超出上限之后
`IddCxMonitorArrival` 会被系统拒绝（`STATUS_NOT_SUPPORTED`），于是适配器起来了、监视器也创建了，
**但桌面上就是没有这块屏**——所以任何设置分辨率、接屏幕的调用都注定失败。

**升到 v1.5.1 即可。** 这一版把模式表压到 11 × 5 = 55 种，并给 `add_resolution` 加了硬上限，
安装脚本也会在发现表太大时自动重置。已经中招的机器，点一次
**「安装 / 修复驱动」** 就会修好（设备重启后生效）。
自检方法：重启一次程序，日志里驱动就绪那一行会显示模式数量（2.4.9 和 3.2.0 起的版本都可以在 `≡ → 设置 → 关于` 点一下「检查更新」触发刷新）。

**Q：「虚拟显示器无法激活（未上桌面）」还有别的原因吗？（1.9.2 起程序会自己先试一遍）**
A：有，而且跟驱动装没装好、模式表有多大都没关系。一块**不在桌面上**的屏，Windows 只能从注册表读「你上次是什么模式」，而驱动那边的模式表是会变的（`add_resolution` 在表满时会删掉自己加过的行，重装驱动会整张覆盖）。两边对不上，`ChangeDisplaySettingsEx` 就从 -1 一路失败到 -2，屏永远上不了桌面。另外 `\\.\DISPLAYnn` 这个编号不是身份——一次 Extend、一次驱动重启就会变（实测见过 167 → 172），认死这个名字就会一直在 attach 一块已经不存在的屏。

**1.9.2 起**，程序会：① 从驱动**此刻**报的模式表里挑最接近的一个再 attach；② 每一轮重新解析显示号（日志里的「显示号变了：…」）；③ 六轮都不行就**重启一次驱动设备节点**再试三轮（日志「重启虚拟屏的设备节点再试」「重启驱动之后它上桌面了」）；④ 仍然失败时打一行「诊断：…」，把驱动状态、设备节点开关、适配器、显示器个数、可用模式数、桌面路径数都写出来。真遇到还是开不起来，把带「诊断：」的那一行连同前后十行发到 issue 里就够了。

**Q：点「安装 / 修复驱动」失败或没有反应？**
A：**3.1.0 起驱动开关不再经过 PowerShell**，而是直接调用系统自带的 `pnputil`（隐藏运行，不弹窗口）；只有安装 / 卸载驱动仍在后台隐藏运行随包的 `tools\vdd_install.ps1` / `tools\vdd_uninstall.ps1`。
如果这台机器上的 Windows PowerShell 起不来（常见于「纯净版」、LTSC 一类精简过的 Windows，脚本一行都没跑，所以日志会是空的），可以用管理员身份打开命令提示符，运行 `tools\vdd_install_cmd.bat` —— 这是一条**完全不用 PowerShell 的安装路**：只用 Windows 自带的 `certutil` 和随包的 `nefcon` 把驱动装进去（签名者证书随包装在 `tools\vdd_signer.cer`）。
启动日志不再打印 `PowerShell:` 行；在以 `--no-elevate` / `DX_NO_ELEVATE` 非提权方式启动时，需要管理员权限的操作会直接提示「没有管理员权限」。


**Q：怎么升级到新版本？**

A：3.2.0 起程序内更新已经可用了。手动检查：打开 `≡ → 设置 → 关于`，点「检查更新」；想看测试版就先在同页勾上「测试版也算上」。发现新版本后会弹窗列出更新说明，可以点「打开下载页」或「下载并安装」。`下载并安装` 会把安装包下载到数据目录的 `updates\` 里并校验：下载地址必须是 GitHub 官方域名（https）、发布页必须给出 SHA256、字节数一致、SHA256 匹配、文件开头是 `MZ` 且是 PE 文件——**任何一条不过就不安装**。校验通过后在后台隐藏运行 `apply_update.ps1`：等当前进程退出（最多 180 秒）→ 用 `/SILENT /NORESTART /DIR=<安装目录>` 静默安装 → 自动重启新版本 → 删除安装包和脚本 → 在更新目录留下 `apply_update.log`，全程不出现窗口。

自动检查：程序启动约 3 秒后，如果设置里「启动时自动检查新版本」开着（默认开，接受条款后生效），会按「测试版也算上」的勾选检查一次；发现新版本会发托盘通知，没在投屏、且这个版本还没提示过时弹一次窗（每个版本只弹一次）。

程序内更新的代理顺序是 环境变量 > IE 系统代理 > 直连；IE 系统代理不支持 PAC，需要的话请设置 `HTTP_PROXY` / `HTTPS_PROXY`。

**3.0.2 / 3.1.0 里没有这套更新实现**：如果现在装的是这两个版本，请从 [Releases](https://github.com/Blank2007/DroidExtend/releases) 手动下载 `DroidExtend-Setup-3.3.0.exe` 覆盖安装一次，之后程序内更新才可用（3.2.0 起已有程序内更新，3.2.0 → 3.2.1 → 3.2.2 → 3.3.0 直接走更新即可）。2.4.9 仍保留原来的程序内「检查更新」，但那里只提供更新提示和下载页；想升级到 Rust 版还是从 Releases 手动下载安装包。测试版是拿来试新东西的，可能不稳，不想尝鲜就保持不装。

**Q：更新时提示“本程序没有代码签名证书”，是不是不安全？**
A：这是实情，得说清楚：这个项目没有买（也不打算买）代码签名证书，所以 Windows
不会给安装包盖“已签名”的章，程序也**不会假装**它是签过名的——更新确认框里直接写明。
实际的完整性依靠**校验和**：SHA256 同时来自 GitHub API 的 `digest` 字段和 release
正文里的校验表，两处必须对得上才会安装。这能挡住下载被篡改、被中间人换包、
以及代理返回半截文件，但挡不住「GitHub 仓库本身被人控制」这种前提性攻击。
介意的话可以只从 [Releases](https://github.com/Blank2007/DroidExtend/releases)
页面手动下载，并自己核对那里的 SHA256。3.2.0 起程序内更新已可用，但它没有代码签名，也没有安装结果回执（`apply_update.log` 只写在更新目录里），需要手动核对时同样以 release 页给出的校验表为准。

**Q：手机画面上只有壁纸和任务栏，看着跟主屏一模一样？**
A：这正是**扩展成功**的样子 —— 新接上的显示器默认就是一张同样的壁纸，
Windows 还会在上面再画一条任务栏，所以空着的拓展屏一眼看去和主屏没区别。
窗口在**主屏**上，手机当然看不到：把任意窗口往拓展屏方向（默认是主屏右侧）拖过去，
手机上立刻就出现那个窗口。日志里的
`拓展屏就绪: \\.\DISPLAY20 -> 1920x1080@60 at (2560,0)` 就是它的桌面坐标，
`投屏已开始: extend …` 表示流的就是这块屏。

**Q：手机黑屏 / 只有状态文字？**
A：手机锁屏了。按一下电源键唤醒、解锁，App 会自动重连（每 700 ms 重试一次）。

**Q：一直显示“等待手机连接…”？**
A：`adb devices` 看一下有没有 `unauthorized`——那是手机上没点允许。允许之后主窗口状态行会在几秒内自己刷新（程序每 4 秒查一次 adb），不用重开。

**Q：点了开始投屏，桌面没变化？**
A：看日志里 `ChangeDisplaySettingsEx -> SUCCESSFUL` 那行。
如果是 `FAILED`，通常是分辨率不在驱动模式表里，程序会自动选最近的可用模式并记在日志里。

**Q：停止之后桌面布局乱了？**
A：正常情况下 `停止` 会把虚拟屏从系统里摘掉，桌面宽度自动收回。如果中途**强杀**进程
（任务管理器结束、拔线），虚拟屏可能留在系统里 —— 重新跑一次 `DroidExtend.exe`，
点一下 `开始投屏` 再点 `停止` 就能收干净；也可以到「显示设置」里把它设为「断开连接」。

**Q：触摸没反应？**
A：先看手机 App 状态栏有没有显示延迟数字（说明隧道通了）。触摸走的是 `tcp:27184`，
重新插线后 `adb reverse` 会失效 —— 点一次「停止」再「开始投屏」会把隧道重新建起来（3.3.0 起触摸关闭时只建视频隧道，开启触摸后会自动补建 `tcp:27184`）。
3.3.0 起关闭触摸期间在手机上点按不会生效，重新开启后也不会补发关闭期间的旧点击。

**Q：电脑停止投屏后，手机 App 自己关掉了？**
A：3.3.0 起手机端「显示设置」里有个「断开连接或停止投屏后 5 秒自动退出」开关，默认开启：电脑点「停止」或连接断开 5 秒后，手机 App 自动退出回到桌面。想留在 App 里就把它关掉；从未连接成功时不会自动退出。

**Q：为什么 NVIDIA 控制面板（或 AMD 软件）里看不到虚拟屏？**
A：这是平台限制，不是程序没装好。NVIDIA / AMD 控制面板只枚举接在显卡**物理输出口**（HDMI / DisplayPort）上、并且经 I2C / EDID 完成握手的显示器；虚拟屏是 Windows IddCx 软件虚拟显示驱动（MttVDD），没有物理接口也没有 EDID，所以不会出现在 NVIDIA 控制面板里（同样，G-SYNC、RTX HDR、RTX Video、数字振动、DSR 这些也只对物理屏生效）。虚拟屏的分辨率 / 刷新率请用本程序设置里的「画面」页（或 Windows 的显示设置）调整；如果确实需要在 NVIDIA 控制面板里看到并控制，只能给物理显卡输出口接一个 EDID 诱骗器。

**Q：主界面指标一直是 `-` / 想换采集显卡？**
A：3.3.0 起四项指标（采集 fps、发送 Mbps、手机 fps、上屏 ms）与「采集显卡」会随会话实时刷新，没在投屏时显示 `-`。如果指标在投屏中仍是 `-`，先确认 exe 是 3.3.0 或更新版本；想换采集卡：`≡ → 设置 → 设备 → 采集显卡` 选「自动（推荐）」或指定某张卡，下次开始投屏生效（日志里会写「采集显卡: …」）。选 AMD 核显 + AMF 编码时同样由 ddagrab 采集（3.3.0 已修，以前会回退 gdigrab 或没有画面）。

**Q：换手机会不会要重新打包？**
A：不用。协议和分辨率都是运行时握手的，任何 Android 5.0+ 的 arm64/arm 手机都能装。

### 华为 / 鸿蒙（HarmonyOS）设备

华为设备要先多做三件事，否则大概率是“识别不到设备”或“点了没反应”：开发者选项里打开
**「仅充电时允许 ADB 调试」**、把 USB 用途改成「传输文件」（别停在「仅充电」）；装过
DevEco Studio / 华为电脑管家的话，**hdc 会抢走设备**（adb 和 hdc 共用 8710 端口），
结束 `hdc.exe`、退出这两个程序再插线；手机端 App 装不上，是鸿蒙**纯净模式**在拦，
去 `设置 → 系统和更新 → 纯净模式` 关掉。症状对号入座表、已知限制（鸿蒙 4.x 是 AOSP 兼容层、能用；
纯血鸿蒙 NEXT / 6.0 不行），以及发 issue 该带哪些信息，见 **[docs/HUAWEI.md](docs/HUAWEI.md)**。

---

## 七、重新构建 APK / exe / 安装包（可选）

构建与发版工具已全部迁入 Rust 的 `xtask`（阶段 11 起，不再需要 Python）。在仓库根目录（`cargo xtask` 别名见 `rust/.cargo/config.toml`；也可写全 `cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- <子命令>`）：

```powershell
cargo xtask build apk             # 产物 dist\DroidExtend.apk
cargo xtask build exe             # 产物 dist\dx-app-<版本>.exe
cargo xtask build installer       # 产物 dist\DroidExtend-Setup-<版本>.exe（需要 Inno Setup 6 的 ISCC）
cargo xtask build all
# 任意 build 子命令都可以加 --dry-run（只打印计划）或 --json（机器可读输出）
```

* `build apk`：在 `rust/xtask/src/build.rs` 中原生实现 aapt2 → javac → D8 → miniz_oxide 打包（dex 固定时间戳 1980-01-01）→ zipalign → apksigner 签名并校验，使用随包的 `tools/sdk` 与 JDK；也可双击 `构建手机端 APK.bat`（UTF-8 无 BOM + `chcp 65001` 包装，调用 `cargo xtask build apk`）。不需要装 Android Studio，也不需要 Gradle。
* `build exe`：`cargo build -p dx-app --release --offline`，把 `rust\target\release\dx-app.exe` 复制为 `dist\dx-app-<版本>.exe`。
* `build installer`：调用 Inno Setup 6 的 ISCC（`DX_ISCC` → `%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe` → Program Files → PATH），脚本在 `tools/installer/DroidExtend.iss`。

几个容易踩的点：

* 资源要 **`aapt2 compile --dir android\res` 先编成 `res.zip`**，再把 zip 当位置参数交给 `aapt2 link`；
  并且必须给 `link` 加 **`--java <dir>`** 才会生成 `R.java` —— 不给的话，任何用 `R.color.xxx`
  的代码都会以 `找不到符号 R` 编译失败。生成出来的 `R.java` 要一并丢给 javac。
* 版本号只写在 `rust/Cargo.toml` 的 `[workspace.package] version`：`cargo xtask set-version <版本>` 或 `cargo xtask bump <major|minor|patch>` 会同步 8 个文件中的 24 处版本字面量（`Cargo.lock`、`AndroidManifest.xml`、安装器脚本与契约测试等；`cargo xtask verify-version` 校验；只有版本字符串变化时 versionCode 才 +1）。不要在命令行上手改 `--version-code/--version-name`，避免出现第二个真相来源。
* 签名密钥在 `android/droidextend.keystore`（不在 `android/build/` 里，因为 `--clean` 会删掉那个目录）。
  换密钥会让后续安装一律 `INSTALL_FAILED_UPDATE_INCOMPATIBLE`，只能先卸载再装 —— 而 `dx-device`
  的 `install()`（3.0.0 起；2.4.9 及以前是 `host/adb.py`）已经会在撞上这个错误时自动 `uninstall()` 重装。

图标（`android/res/mipmap-*` 和 `DroidExtend.ico`）是画出来的，不是素材，产物已经提交在仓库里
（根目录 `DroidExtend.ico` 的 16–256 七个尺寸与 Android 那套 `mipmap-*`，含自适应图标的前景与背景层；
两边是同一张图，前景按 46% 画，两层叠起来和电脑上那个 D 一样大）。
生成它们的新脚本 `tools\make_icon.py`（需要 Pillow）已随阶段 10 移除，2.4.3 之前的旧脚本 `android\make_icon.py` 也随阶段 11 的 Python 清理移除；产物保留，要改图标需自备工具。

安装程序会把这个 exe 装成 `DroidExtend.exe`；免安装时直接运行 `dx-app-<版本>.exe gui`（改名为 `DroidExtend.exe` 后直接双击也可以，隐式进入 GUI）。界面 HTML/CSS/JS 在 `rust\dx-shell\web\`，编译时由 `dx-shell/src/assets.rs` 用 `include_str!` / `include_bytes!` 嵌入可执行文件，不再需要 `--add-data` 之类的打包步骤，也不再使用 PyInstaller / `--onedir`。

---

## 八、重新构建 Windows 安装包与发版

装了 [Inno Setup 6](https://jrsoftware.org/isdl.php)（或者
`winget install --id JRSoftware.InnoSetup`）之后：

```powershell
cargo xtask build installer     # 自动查找 ISCC（DX_ISCC → %LOCALAPPDATA% → Program Files → PATH）
# 或直接调用 ISCC：
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" ".\tools\installer\DroidExtend.iss"
```

产物直接覆盖 `dist\DroidExtend-Setup-<版本>.exe`（约半分钟，lzma2/max）。

脚本在 `tools/installer/DroidExtend.iss`，要点：

* 只打包**运行期**需要的文件：`dist\dx-app-<版本>.exe`（安装为 `DroidExtend.exe`）、`tools\ffmpeg`、`tools\native`、
  `tools\platform-tools`、`tools\vdd`、`tools\vdd_install.ps1`、`dist\DroidExtend.apk`。
  3.0.0 起不再有 `_internal\` 运行库目录。
  **`tools\sdk`（251 MB）和 `tools\vdd\*.zip` 不打包** —— 它们只在重建 APK 时用得上，
  正是它们把项目从 114 MB 撑到 365 MB。
* 开始菜单、桌面快捷方式与开机自启都带 `gui` 子命令启动 `DroidExtend.exe`；另有一个「修复：回到单屏」快捷方式（`--fix-display`）。3.2.1 起桌面快捷方式任务去掉 `checkedonce` 并设 `[Setup] UsePreviousTasks=no`（不继承旧版取消勾选状态；否则 3.2.0 的 `Deselected Tasks: desktopicon` 会让升级后桌面快捷方式仍不刷新），升级时默认勾选并刷新（带 `gui` 参数）；安装器在检测到旧版本时沿用「应用和功能」记录的旧目录并在向导第一页提示（`[CustomMessages]` 的 `cn.SelectDirReuse` / `en.SelectDirReuse`）。升级安装时 Inno Setup 不会运行旧卸载器：安装器先结束运行中的 `DroidExtend.exe`，以 `UninstallLogMode=overwrite` 覆盖旧卸载日志并新增 `[InstallDelete]` 清除旧 `_internal` / `_runtime`（升级后再卸载不会误删用户数据），把 `settings.json` 备份到临时目录（防御性，新文件就位后若缺失则恢复），并清理旧自启项（计划任务 `DroidExtend` 与注册表 `HKCU\...\Run`）。
* 卸载默认保留 `settings.json`、日志与缓存（升级安装后再卸载同样默认保留），只有带 `/DELETEUSERDATA` 参数运行卸载程序才一并删除用户数据；虚拟显示驱动保留，需另去设备管理器卸载。
* 首次安装默认装到 `{localappdata}\Programs\DroidExtend`（`DefaultDirName`）；`UsePreviousAppDir=yes`：检测到旧版本时沿用卸载注册表（「应用和功能」）记录的上一次安装位置（不是写死路径），并在向导第一页提示。`PrivilegesRequired=admin` —— 安装时会弹一次 UAC。
  程序运行时要往自己的目录里写 `tools\tmp` 下 adb 的临时文件（装进 `Program Files` 普通权限写不进去），
  加上触摸注入要过 UIPI、开关驱动设备节点也要管理员，所以安装本身就要一次提升。
* 虚拟显示驱动属于系统级组件，安装包**不代劳**，留给程序里「设置 → 设备 → 安装 / 修复驱动」去装。
* 中文界面是拿英文 `Default.isl` 打底、在 `[Messages]` 里覆盖文案的
  （官方 `ChineseSimplified.isl` 的下载源当时都拿不到）；脚本文件必须存成**带 BOM 的 UTF-8**，
  否则 Inno 会按 ANSI 解析，中文全乱。
* 改脚本时注意：`[Setup]` 段用 `=`，而 `[Files] / [Icons] / [Run] / [Tasks]` 段的参数用 **`:`** ——
  写成 `Comment="…"` 会直接编译失败（`Unrecognized parameter name`）。

### 发版（维护者）

正式版（不带 beta 警告）：

```powershell
cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- release 3.3.0 --notes dist\notes-3.3.0.release.md `
  --asset dist\dx-app-3.3.0.exe --asset dist\Stage17-AcceptanceReport-zh.md `
  --asset dist\Stage17-AcceptanceReport-en.md --asset dist\Stage17-Evidence-and-Release.zip `
  --branch rust-rewrite
```

beta 预发布：

```powershell
cargo xtask auto-release 3.2.3 --notes dist\notes-3.2.3.release.md
```

* `release` 只发布不重建：先 `cargo xtask build all` 并人工检查产物；它负责 `set-version` 等版本同步、`git add` / `commit` / annotated tag / push、GitHub Release 与资产上传，并在正文末尾追加各资产大小与 SHA256 的「校验」表（笔记已含 `## 校验` 或 `### 校验` 时不重复追加）。支持 `--dry-run`、`--prerelease`、`--bump`、`--message`、`--build`。
* `auto-release` 依次执行 fmt → clippy → 构建全部产物 → `cargo test --workspace --all-targets` → `xtask check` → 产物校验，再发布预发布；beta 正文开头固定三行 `⚠️极度不建议更新该beta版`（发布后会校验 prerelease、三行警告、正文中的资产大小与 SHA256、latest 不指向预发布）。`--dry-run` 只打印计划。
* 版本相关命令：`cargo xtask set-version <版本>`、`cargo xtask bump <major|minor|patch>`、`cargo xtask verify-version`、`cargo xtask check`、`cargo xtask hash <文件> [--json]`、`cargo xtask build-info [--json] [路径]`。
* git 不在 PATH 上时设 `GIT_EXE=<git.exe 路径>`；上传直连失败时设 `DX_UPLOAD_PROXY=http://127.0.0.1:7897`。token 依次从 `GITHUB_TOKEN`、`%USERPROFILE%\.config\droidextend\github.token`、`%LOCALAPPDATA%\DroidExtend\github.token` 读取，不写进 `.git/config`。
* 旧版产物（如 3.0.0）保留在 `dist\`，不要覆盖或删除；新版本使用新文件名。

---

## 九、致谢、联系与许可

### 用到的第三方组件

这个项目是站在别人的肩膀上的，下面这些组件**不是我写的**，在此一并致谢：

| 组件 | 用途 | 许可 | 出处 |
| --- | --- | --- | --- |
| **Virtual Display Driver (VDD)** | 让 Windows 真的多出一块虚拟显示器 —— “真扩展桌面”的地基 | MIT | [VirtualDrivers/Virtual-Display-Driver](https://github.com/VirtualDrivers/Virtual-Display-Driver) |
| **nefcon** | 静默安装／卸载设备驱动（代替手工开设备管理器） | MIT | [nefarius/nefcon](https://github.com/nefarius/nefcon) |
| **FFmpeg** | `ddagrab` 桌面复制 + `h264_nvenc` 硬件编码（以独立进程调用；2.0.0 起是原生采集器的回落路径） | GPL-3.0 | [ffmpeg.org](https://ffmpeg.org/) |
| **NVIDIA Video Codec SDK** | `nvEncodeAPI.h` 头文件与 NVENC 零拷贝接口（`RegisterResource` / `MapInputResource`）；2.0.0 起原生采集器直接调它 | NVIDIA SDK License | [developer.nvidia.com/video-codec-sdk](https://developer.nvidia.com/video-codec-sdk) |
| **Android SDK Platform-Tools (adb)** | 安装手机端 APK、建立两条 `adb reverse` 隧道 | Apache-2.0 | [developer.android.com](https://developer.android.com/tools/releases/platform-tools) |
| **R8 / D8** | 只在**构建** APK 时把 Java 编成 dex（运行期不分发） | BSD-3-Clause | [r8.googlesource.com/r8](https://r8.googlesource.com/r8) |
| **Rust** | 程序本体（`rust/` 下的 `dx-app`、`dx-shell`、`dx-session` 等 crate） | MIT / Apache-2.0（Rust 标准库与工具链） | [rust-lang.org](https://www.rust-lang.org/) |
| **tao / wry** | 原生窗口与 WebView2 绑定（`dx-shell`） | Apache-2.0 / MIT | [tao](https://github.com/tauri-apps/tao) · [wry](https://github.com/tauri-apps/wry) |
| **serde / serde_json / miniz_oxide** | 配置与协议序列化、APK 内 ZIP 解压 | MIT / Apache-2.0 / Zlib | [crates.io](https://crates.io/) |
| **Microsoft Edge WebView2** | 界面渲染（2.4.2 起界面是 HTML/CSS，用系统自带的 WebView2 显示；3.0.0 起经 `wry` / `webview2-com` 调用，`WebView2LoaderStatic` 静态链接进 `DroidExtend.exe`，Evergreen Runtime 不随包分发） | 免费可再分发组件（微软） | [learn.microsoft.com](https://learn.microsoft.com/microsoft-edge/webview2/) |
| **Inno Setup** | 生成安装程序 | Inno Setup License | [jrsoftware.org](https://jrsoftware.org/isinfo.php) |

许可全文、版权声明和每个组件的具体分发内容，都写在
**[`第三方组件许可.txt`](第三方组件许可.txt)** 里（安装包里也有，程序里走
`≡ → 设置 → 关于 → 第三方组件许可` 可以直接打开）。本项目从 3.3.0 起以 **MITNC-1.0（MIT + NO CLAUDE）** 许可发布——源码可用，非 OSI 开源，除 Anthropic, PBC 及其关联方外可使用、修改和分发，全文见 [LICENSE](LICENSE)；第三方组件则保留各自的 MIT / Apache-2.0 / BSD 等许可，这些许可都要求
「分发二进制时一并附上声明」，所以这份文件是随安装包一起走的，不是可选项。旧组件（Python / Tcl-Tk / pywebview / pythonnet / PyInstaller）的历史段落已在 3.0.0 收尾时彻底清理：文件现为 8 节、249 行、14,166 B（VDD、nefcon、FFmpeg、adb、R8/D8、WebView2、Inno Setup、没有用到的；阶段 10 收尾时为 249 行、14,074 B，阶段 11 删去 `make_icon.py` 的提及后为 247 行、13,916 B，3.3.0 把首段项目许可改为 MITNC-1.0 后为 249 行、14,166 B），不再出现这些旧组件名。

### 参考过的实现

2.0.0 的原生采集器不是凭空想出来的。桌面复制 API 自带光标形状，怎么把这块形状贴回画面、
整条「采集 → 编码」流水线该怎么摆，都是照着别人踩过的路走的。

| 项目 | 它给了什么 |
| --- | --- |
| [Microsoft Learn · Desktop Duplication API](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nn-dxgi1_2-idxgioutputduplication) | `AcquireNextFrame` / `GetFramePointerShape` / `PointerPosition` 的语义，包括「光标只随桌面更新一起回来」这条最容易踩空的规则 |
| [DirectX-Graphics-Samples · DesktopDuplication](https://github.com/microsoft/DirectX-Graphics-Samples) | DDA + D3D11 的最小可用骨架；`COLOR` / `MONOCHROME` 两种光标形状的判定思路 |
| [OBS Studio · win-capture](https://github.com/obsproject/obs-studio/tree/master/plugins/win-capture) | 光标是「单独一张图 + 一个位置」，不该指望它烧在桌面帧里；光标尺寸要按实际资源的宽高取，不要用系统度量 |
| [Sunshine](https://github.com/LizardByte/Sunshine) | VRAM 直通（桌面复制 → 编码器全程不落系统内存）这条路走得通；也证明在 D3D 里画光标是常规做法 —— 我们把这一步交给视频处理器的第二路输入，省掉一次额外的绘制 |
| [FFmpeg · ddagrab](https://ffmpeg.org/ffmpeg-filters.html#ddagrab) | 1.8.5 到 1.9.3 用的采集路径，也是这一版要替换掉的对象；有它做对照才知道慢在哪 |
| [NVIDIA Video Codec SDK 示例](https://github.com/NVIDIA/video-codec-sdk) | NVENC 的配置流程（`NV_ENC_PRESET_CONFIG` → `NV_ENC_INITIALIZE_PARAMS` → `EncodePicture` → `LockBitstream`）与 `P1`–`P7` 预设、`ULTRA_LOW_LATENCY` 档的含义 |

上面这些项目，代码一行都没有复制进本仓库，参考的是**做法**和**踩过的坑**。
本项目自己的代码（`rust/` 的 Rust、`android/src/` 的 Java、`tools/` 的脚本、
图标和文档）以 **MITNC-1.0（MIT + NO CLAUDE）** 许可发布（源码可用，非 OSI 开源；Anthropic, PBC 及其关联方不在授权范围内），见 [LICENSE](LICENSE)。
图标最初是 `tools/make_icon.py` 用代码画像素生成的（根目录的 `DroidExtend.ico` 与手机端那五档 mipmap），
没有使用任何现成素材或字体；该脚本已随阶段 10 移除，产物保留。`android/make_icon.py`（2.4.3 之前只管
Android 那半边）也已随阶段 11 的 Python 清理移除。

> ⚠️ **如果你发现这里用了你的作品却漏了署名，或者署名／许可写错了，
> 请联系我，我会在下一个版本里补上。有侵权也请直接联系，我会立刻处理。**

### 联系我

| | |
| --- | --- |
| 👤 **作者** | [@Blank2007](https://github.com/Blank2007)（Void_Blank） |
| 🐙 **GitHub** | 提 Issue / 建议 / 反馈 bug：[**Blank2007/DroidExtend/issues**](https://github.com/Blank2007/DroidExtend/issues) —— 这是最快的联系方式 |
| 💬 **GitHub 讨论** | 也欢迎直接来仓库 [主页](https://github.com/Blank2007/DroidExtend) 点 ⭐ 或开 Discussion |
| 📧 **邮箱** | 1553008865@qq.com |
| 📧 **备用邮箱** | lsw1553008865@gmail.com |

### 最后说一句

这个软件——从最初的第一行 Python 到现在的 Rust、到 APK、从图标到安装包、包括这份 README——
**全部由 AI 编码代理（DeepSeek Harness / deepseek-flash）在 2026-10-10 的一次会话里写完**。
人类（[@Blank2007](https://github.com/Blank2007)）负责提需求、给方向、插上真机测试和验收。
整个过程、踩过的每一个坑和所有实测数据都在 **[开发日志.md](开发日志.md)** 里
（英文版 **[CHANGELOG.en.md](CHANGELOG.en.md)**）。
