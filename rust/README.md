# DroidExtend Rust 工作区（v3.4.0）

<p align="center"><b>简体中文</b> · <a href="README.en.md">English</a></p>

DroidExtend 的 Windows 宿主（`dx-app`）、Android 客户端与构建/发布工具，当前版本 **3.4.0**（2026-12-25）。

- 版本源：`Cargo.toml` 的 `[workspace.package].version`；`dx-core::VERSION` 由它编译而来，`cargo xtask verify-version` 校验其余版本字面量。
- 工具链：Rust 1.100.1（`rust-toolchain.toml`，`x86_64-pc-windows-msvc`）。
- 许可：MITNC-1.1（MIT + No Capture，见仓库根目录 `LICENSE`）。

## 成员

| 成员 | 职责 |
| --- | --- |
| `dx-core` | 配置 schema、版本、路径与日志、错误类型 |
| `dx-protocol` | 视频头与载荷格式、触控记录、时钟漂移 |
| `dx-device` | ADB 子进程、设备发现、APK 版本与安装 |
| `dx-display` | Win32 显示控制与虚拟显示器驱动 |
| `dx-media` | 原生采集 / ffmpeg 子进程、编码器选择 |
| `dx-input` | 触控监听与 `SendInput` 注入 |
| `dx-session` | 会话状态机与流服务 |
| `dx-update` | 程序内更新（查询、校验、下载、安装脚本） |
| `dx-lan` | 无线局域网直连：UDP 发现、6 位配对码、token 与配对存储 |
| `dx-engine-protocol` | UI↔Engine 强类型协议（信封、请求/响应/事件、DTO、错误、版本与能力协商） |
| `dx-ipc` | UI↔Engine 的 Windows Named Pipes 传输（分帧、请求匹配、事件队列、超时、对端校验、重连） |
| `dx-engine` | Engine 进程入口（`DroidExtend.Engine.exe`）、服务层与 UI 命令分发 |
| `dx-shell` | 原生窗口（tao/wry + WebView2）、托盘、单实例 |
| `dx-app` | 入口、子命令与 GUI 后端 |
| `xtask` | 版本、检查、构建与发布入口 |

## 命令

在 `rust/` 目录执行：

```powershell
cargo xtask version          # 工作区版本与成员
cargo xtask check            # 运行全部测试并汇总
cargo xtask verify-version   # 校验版本字面量
cargo xtask build all        # 构建 APK、exe、安装包到 dist/
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
```

`cargo xtask` 是 `.cargo/config.toml` 中的别名（`run --package xtask --`）。

## 文档

- 项目介绍：[根 README](../README.md)
- 开发约定：[AGENTS.md](../AGENTS.md)
- 验收报告与决策记录：[docs/](../docs/)
