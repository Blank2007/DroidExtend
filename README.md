<p align="center">
  <a href="assets/intro-zh.svg"><img src="assets/intro-zh@2x.png" alt="DroidExtend —— 用一根 USB 数据线，把安卓手机变成 Windows 的第二块显示器" width="100%"></a>
</p>

<p align="center">
  <b>简体中文</b> · <a href="README.en.md">English</a>
</p>

<p align="center">
  <a href="https://github.com/Blank2007/DroidExtend/actions/workflows/ci.yml"><img src="https://github.com/Blank2007/DroidExtend/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MITNC--1.1-red.svg" alt="License: MITNC-1.1"></a>
  <img src="https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011-0078D6.svg" alt="Platform: Windows 10 / 11">
  <img src="https://img.shields.io/badge/Platform-Android%205.0%2B-3DDC84.svg" alt="Platform: Android 5.0+">
  <a href="https://github.com/Blank2007/DroidExtend/releases/latest"><img src="https://img.shields.io/github/v/release/Blank2007/DroidExtend" alt="最新版本"></a>
</p>

# DroidExtend

用一根 USB 数据线，把安卓手机变成 Windows 的第二块显示器。默认是**扩展显示器**（多一块屏，窗口可以拖过去、鼠标直接操作），也支持**镜像**（手机显示电脑桌面）。

## 系统要求

Windows 10 / 11（x64）；Android 5.0 及以上。

## 下载与安装

从 [Releases](https://github.com/Blank2007/DroidExtend/releases/latest) 下载 `DroidExtend-Setup-3.5.0.exe`，双击安装。默认装到 `%LOCALAPPDATA%\Programs\DroidExtend`，检测到旧版本时沿用上次的安装目录。

## 使用

1. 手机打开「开发者选项 → USB 调试」，用 USB 数据线连接电脑，并在手机上允许这台电脑调试。
2. 打开 DroidExtend，在启动时的 UAC 弹窗点「是」。首次使用在 `≡ → 设置 → 设备` 点 **安装 / 修复驱动**，安装虚拟显示器驱动。
3. 在 `≡ → 设置 → 画面` 选择显示模式（扩展显示器 / 镜像）、分辨率与帧率，点 **▶ 开始投屏**。手机端 APK 会自动安装。
4. 点 **■ 停止** 结束投屏。

完整说明见应用内 `≡ → 使用说明`。

## 无线连接（Wi‑Fi）
感谢 [@E1021](https://github.com/E1021) 提供的方案 （详见[issue#7](https://github.com/Blank2007/DroidExtend/issues/7)）

手机和电脑在同一局域网（或电脑热点、Tailscale）时，也可以不用 USB 数据线投屏：

1. 手机打开 DroidExtend（投屏中，或点右上角齿轮打开「投屏设置」浮窗）；电脑端首页把「有线 / 无线」切到「无线」，在设备下拉里等手机出现。若广播不通（路由器隔离、Tailscale 等），在手机浮窗的「手动添加电脑地址」里输入电脑端显示的本机地址（如 `192.168.1.5:27185`）。
2. 在电脑端设备行点「配对」：手机弹出配对窗口并显示 6 位配对码（120 秒内有效），把这 6 位码输入电脑端即可完成配对。配对由电脑发起，手机上不需要输入任何东西。
3. 配对成功后电脑端会询问是否信任这台设备：「信任并记住」以后可直接点「连接」；「不信任并忘记」会删除这台设备；「稍后再说」保留配对，下次连接仍需重新配对。点「连接」（或「开始投屏」）后电脑开始监听并向手机发送连接请求，手机自动连上。
4. 无线连接由电脑发起；如果电脑请求的连接方式（无线，或 USB 启动时的有线）和手机当前选的方式不一样，手机会先弹出确认卡片，由你选择「切换」或「保持当前」，不会悄悄改掉所选方式。手机端「投屏设置」浮窗可断开 / 忘记已配对的电脑、手动添加电脑地址；电脑端设备下拉里同样能连接、断开、忘记。切换有线 / 无线不会关闭浮窗。
5. 无线连接暂时断开时，电脑保留画面并等待重连 30 秒（显示剩余秒数），手机显示「连接断开了」卡片并提供「重新连接」与「断开」按钮，也会自动重试；30 秒内重新连上就直接回到投屏。30 秒超时或点「停止」才会结束会话并摘下虚拟屏。

端口默认视频 27183、触控 27184、发现 27185，可在 `≡ → 设置 → 设备 → 高级：监听端口` 修改（下次开始投屏或重启后生效）。安装程序会为 `DroidExtend.Engine.exe` 添加防火墙规则；诊断会检查三个端口是否被占用。扩展显示器模式需要以管理员身份运行 DroidExtend（切换虚拟显示器设备需要管理员权限），非管理员时请使用镜像模式。

手机端「投屏设置 › 更多设置 › → 关于 → 检查更新」可查看并下载新版本，下载进度直接显示在右栏（下载完成后由系统安装确认界面接管）。手机和电脑默认都会在启动时与每次连接后核对新版本，发现新版本会先询问是否更新、由你决定是否更新；手机端可在「设置 → 关于 → 自动检查更新」关闭。

## 公告

应用会从本仓库 `main` 分支的 [announcements.json](announcements.json) 拉取公告：有新公告时启动后自动弹窗，并在首页「公告」按钮显示未读红点；点击「公告」按钮查看后才算已读并消除红点，自动弹出的弹窗不会消除红点。有新公告时还会发一条 Windows 系统通知。公告检查可在 `≡ → 设置 → 关于 → 公告` 开关，公告的系统通知可在 `≡ → 设置 → 通知` 里开关，旁边还有「Windows 通知设置」按钮方便检查系统设置。发布公告只需编辑该文件并推送到 `main`，无需发布新版本。

## 从源码构建

需要 Rust 1.100.1（见 `rust/rust-toolchain.toml`）。在 `rust/` 目录执行：

```powershell
cargo xtask build all      # 构建 APK、exe 与安装包到 dist/
cargo xtask check          # 运行全部测试
```

开发说明见 [rust/README.md](rust/README.md)。

双进程拆分（Engine 进程与服务层、UI 进程与 Bridge 改造、视频与高频通道结论、进程生命周期与稳定性、独立构建与更新、资源占用与性能复测、最终验收与交付报告）的进展见 [docs/STAGE24_ENGINE.md](docs/STAGE24_ENGINE.md)、[docs/STAGE25_UI_BRIDGE.md](docs/STAGE25_UI_BRIDGE.md)、[docs/STAGE26_VIDEO_CHANNEL.md](docs/STAGE26_VIDEO_CHANNEL.md)、[docs/STAGE27_LIFECYCLE.md](docs/STAGE27_LIFECYCLE.md)、[docs/STAGE28_BUILD_UPDATE.md](docs/STAGE28_BUILD_UPDATE.md)、[docs/STAGE29_PERFORMANCE.md](docs/STAGE29_PERFORMANCE.md)、[docs/STAGE210_FINAL_ACCEPTANCE.md](docs/STAGE210_FINAL_ACCEPTANCE.md) 与 [docs/ENGINE_PROTOCOL.md](docs/ENGINE_PROTOCOL.md)。

## 致谢与参考

感谢以下第三方组件（完整许可与版权声明见 [第三方组件许可.txt](第三方组件许可.txt)，应用内 `≡ → 设置 → 关于 → 第三方组件许可` 也可打开）：

| 组件 | 用途 | 许可 | 出处 |
| --- | --- | --- | --- |
| **Virtual Display Driver (VDD)** | 虚拟显示器驱动 | MIT | [VirtualDrivers/Virtual-Display-Driver](https://github.com/VirtualDrivers/Virtual-Display-Driver) |
| **nefcon** | 静默安装 / 卸载驱动 | MIT | [nefarius/nefcon](https://github.com/nefarius/nefcon) |
| **FFmpeg** | 采集与编码的回落路径 | GPL-3.0 | [ffmpeg.org](https://ffmpeg.org/) |
| **NVIDIA Video Codec SDK** | NVENC 头文件与零拷贝接口 | NVIDIA SDK License | [developer.nvidia.com/video-codec-sdk](https://developer.nvidia.com/video-codec-sdk) |
| **Android SDK Platform-Tools (adb)** | 安装 APK、建立 adb 隧道 | Apache-2.0 | [developer.android.com](https://developer.android.com/tools/releases/platform-tools) |
| **Microsoft Edge WebView2** | 界面渲染 | 免费可再分发组件 | [learn.microsoft.com](https://learn.microsoft.com/microsoft-edge/webview2/) |
| **Rust · tao · wry · serde · miniz_oxide** | 宿主程序与依赖 | MIT / Apache-2.0 / Zlib | [rust-lang.org](https://www.rust-lang.org/) · [tao](https://github.com/tauri-apps/tao) · [wry](https://github.com/tauri-apps/wry) · [crates.io](https://crates.io/) |
| **R8 / D8** | 构建 APK 时编译 dex | BSD-3-Clause | [r8.googlesource.com/r8](https://r8.googlesource.com/r8) |
| **Inno Setup** | 生成安装程序 | Inno Setup License | [jrsoftware.org](https://jrsoftware.org/isinfo.php) |

参考过的实现（只参考思路与踩坑，未复制代码）：

- [Microsoft Learn · Desktop Duplication API](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nn-dxgi1_2-idxgioutputduplication)
- [DirectX-Graphics-Samples · DesktopDuplication](https://github.com/microsoft/DirectX-Graphics-Samples)
- [OBS Studio · win-capture](https://github.com/obsproject/obs-studio/tree/master/plugins/win-capture)
- [Sunshine](https://github.com/LizardByte/Sunshine)
- [FFmpeg · ddagrab](https://ffmpeg.org/ffmpeg-filters.html#ddagrab)
- [NVIDIA Video Codec SDK 示例](https://github.com/NVIDIA/video-codec-sdk)

开发记录见 [开发日志.md](开发日志.md)（英文 [CHANGELOG.en.md](CHANGELOG.en.md)）；设计决策、协议 / 兼容性冻结与各阶段验收报告见 [docs/](docs/)。

## 链接

- 仓库：<https://github.com/Blank2007/DroidExtend>
- 问题反馈：<https://github.com/Blank2007/DroidExtend/issues>
- 许可：[LICENSE](LICENSE)

作者 [@Blank2007](https://github.com/Blank2007)（Void_Blank）；代码由 AI 编码代理（DeepSeek Harness）编写。
