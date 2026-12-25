# 无线局域网直连（方案二）分阶段执行方案

状态：已与用户确认（m13633 / m13636）。先做阶段 1 UI 原型，等用户审核后再改后端。
相关代码：`rust/dx-device`、`rust/dx-engine`、`rust/dx-session`、`rust/dx-input`、`rust/dx-shell`、`android/`、`tools/installer`。

## 0. 背景与目标

- 现状（3.4.0）：投屏依赖 adb reverse——手机 App 只连 `127.0.0.1:27183`（视频）与 `127.0.0.1:27184`（触控），这两条隧道由电脑端 `adb reverse` 建立。手机不开“无线调试”、不插 USB 时，没有 adbd 监听，电脑无法发现或连接。
- 目标：手机与电脑在同一局域网（或电脑热点、Tailscale）时，**不开无线调试、不插 USB、不依赖 adb**，手机 App 主动连接电脑完成投屏与触控。
- 配对交互放在首页“设备展开栏”（点状态栏设备代码展开）里进行。
- APK 由用户自行前往 GitHub Releases 下载；安卓端增加检查更新，并支持应用内直接下载、安装，更新后自动删除安装包。
- 非目标：adb 无线调试（方案一）；逐窗口投屏；跳过系统安装确认界面自动安装（Android 必须用户点确认）。

## 1. 总体架构

```
手机 App（新增"无线连接"页）                       电脑 Engine
  屏幕显示 6 位配对码 + 本机名                       首页设备展开栏
        │  UDP 广播/发现（默认 27185） ───────────▶  发现附近手机（缓存 5s TTL）
        │  ◀──── 配对请求（HMAC 挑战-响应）────────── 在展开栏输入 6 位配对码
        │  保存 token                                  保存已配对设备（wireless.json）
        │
        │  TCP 视频（默认 27183，手机 StreamClient 主动连 PC，带 token 鉴权）
        │  TCP 触控（默认 27184，手机 InputClient 主动连 PC，带 token 鉴权）
        ▼
   现有视频/触控协议保持不变，只把 host 从 127.0.0.1 换成电脑局域网 IP
```

| 组件 | 职责 |
| --- | --- |
| 手机 App（android/） | 无线连接页（广播、配对码、已配对电脑、连接/断开/忘记、手动 IP）；StreamClient/InputClient 可配置 host/port 与 token；检查更新、下载、安装、清理安装包 |
| `dx-lan`（新 crate，纯 Rust 无第三方依赖） | UDP 发现报文编解码、配对报文与 HMAC 校验、token 生成与加密传输、局域网地址选择 |
| `dx-core` | 复用/提升现有 SHA-256、HMAC-SHA256 实现（现在在 `rust/dx-input/src/auth.rs`，依赖为零）；新增设置键 |
| `dx-engine` | `services/wireless.rs`（发现缓存、配对、连接/断开/忘记、已配对列表）；协议请求/事件/快照扩展；`ui_snapshot` 注入真实设备列表；UI 兼容桥动作 |
| `dx-session` / `dx-input` | 监听地址参数化（USB 模式仍 127.0.0.1；无线模式绑局域网地址）；视频握手 token 校验；触控 `AuthMode::Strict` + 配对 token |
| `dx-shell` + 前端 | 展开栏无线 UI、设置→设备页“高级：监听端口”、删除预览数据、透传新动作 |
| `tools/installer` / `diagnose` | 防火墙入站规则（TCP 视频/触控、UDP 发现，专用网络）；诊断按配置端口检查占用 |

## 2. 发现（UDP）

- 默认 UDP 端口 27185（可自定义，见 §6）。手机 App 在“无线连接”页每 1.5 s 向 `255.255.255.255:发现端口` 与子网广播地址发送 announce 报文（JSON），内容含设备名、应用版本、发现端口、是否可配对。
- 电脑 Engine 监听 `0.0.0.0:发现端口`，记录来源 IP + 报文，缓存 5 s TTL；同一设备按来源 IP 去重。
- 多网卡（Wi-Fi/有线/虚拟网卡/Tailscale）：以收到广播的源 IP 所在网卡为准；Tailscale 等广播不通的网络在手机端「无线连接」页手动输入电脑地址（电脑展开栏显示本机地址，可复制）。
- 不引入 mDNS 依赖（Rust 标准库 `UdpSocket` 足够）；广播被路由器客户端隔离拦截时，回退为手机端手动输入电脑地址（电脑展开栏显示本机地址），并提示开热点或 Tailscale。

## 3. 配对

- 手机端“无线连接”页显示 6 位一次性配对码（120 s 有效、错 5 次作废、可刷新）与一个随机 nonce。
- 电脑端在设备展开栏点“配对”，行内展开 6 位输入框；提交后电脑向手机单播 `pair_request`：PC 名、PC nonce、`proof = HMAC(K, ...)`，以及用 K 派生密钥流加密的 32 字节 token。K 由配对码与双方 nonce 经迭代 HMAC 派生。
- 手机校验 proof 通过后保存 `{pc_id, pc_name, token}`，回 `pair_ok`；失败则累计次数并回 `pair_fail`（不区分“码错/过期”以外细节）。
- 电脑校验 `pair_ok` 后保存 `{device_id, name, ip, ports, token}` 到数据目录 `wireless.json`（仅当前用户，原子写入）。
- 已配对设备不再配对；忘记设备时双端删除 token；配对码与 token 不写日志。

## 4. 连接与鉴权

- 配对后手机主动连接电脑：视频 TCP 视频端口（默认 27183）、触控 TCP 触控端口（默认 27184）；电脑端监听绑定局域网地址（0.0.0.0 或选定网卡，仅无线模式）。
- 视频通道：在现有 hello 握手中增加可选 token 认证字段（`dx-protocol` 向后兼容的增量）；触控通道：复用现有 TouchAuth HMAC（`android/src/com/droidextend/TouchAuth.java`、`rust/dx-input/src/auth.rs`），secret 用配对 token，`AuthMode::Strict`。
- 未配对/错误 token 拒绝连接并限流；电脑端按“来源 IP + token”识别是哪台已配对手机。
- USB/有线模式完全保留：仍绑 127.0.0.1 + adb reverse + 现有认证行为，不受无线模式影响。
- 无线模式下电脑端“开始投屏”改为启动监听并等待手机连上；不再由电脑 `adb install` / 启动 App。

## 5. 电脑端交互

- 首页设备展开栏（无线模式）：
  - 顶部“附近的无线设备”+ 扫描状态 + 刷新；
  - 每行：图标、设备名、IP、状态标签（未配对 / 已配对 / 在线 / 离线）、操作按钮（配对 / 连接 / 断开，已配对设备有“忘记”）；
  - 点“配对”行内展开 6 位配对码输入框 + 取消/配对 + 提示“在手机 DroidExtend 的「无线连接」页查看 6 位配对码”；
  - 行内红字错误：配对码错误 / 已过期 / 设备无响应；
  - 底部显示本机地址（局域网/Tailscale IP + 发现端口，可复制），供手机在广播不通时手动输入；电脑端不需要输入自己的 IP。空态提示同 Wi-Fi 且手机上打开 DroidExtend → 无线连接。
- 状态栏红绿点（Engine 链路 connected 绿、其余红）、有线/无线滑块、设备代码显示逻辑不变。

## 6. 端口自定义（高级选项）

- 默认不改动：视频 27183、触控 27184、发现 27185。
- 设置 → 设备页新增“高级：监听端口”区：视频端口、触控端口、发现端口三个数字输入 + “恢复默认”。默认折叠在高级选项下。
- `rust/dx-core/src/settings.rs` 新增键 `host_port`、`touch_port`、`lan_port`（KNOWN_KEYS 51 → 54），范围 1024–65535 且三者互不相同，非法值回退默认并提示。
- 修改后下次开始投屏或重启 Engine 生效；所有使用端口的地方统一读配置：`dx-session` 视频监听、`dx-input` 触控监听、`dx-lan` 发现、USB 模式 `adb reverse` 映射（`dx-device`）、`diagnose` 端口检查。
- 手机端从发现/配对报文获知电脑三个端口，无需单独配置；手动输入 IP 时格式为 `IP:发现端口`（省略时用默认 27185）。

## 7. 安卓端

- 无线连接页：本机名、6 位配对码（倒计时、刷新）、已配对电脑列表（连接/断开/忘记）、手动输入电脑 IP、等待连接状态提示。
- UDP 广播与接收配对请求；配对成功后保存电脑配置（id、名称、IP、三端口、token）。
- `StreamClient` / `InputClient`：host、port 可配置；USB 模式仍 127.0.0.1；无线模式用电脑 IP + token 鉴权。
- 检查更新：请求 GitHub `releases/latest`，比较 tag 与本地 versionName；启动时静默检查（≥24 h 一次）+ 手动“检查更新”。有新版弹窗 → 应用内下载 APK（HTTPS，存 `cacheDir/updates/`，显示进度）→ 校验大小/SHA-256（若 API 提供 digest）→ 系统安装确认界面 → 新版本启动时删除残留安装包（**更新后自动删除安装包**）。
- 安装方式：使用 `PackageInstaller` 会话提交安装（项目是纯 Java、无 Gradle/AndroidX，避免依赖 FileProvider）；需在 Manifest 声明 `REQUEST_INSTALL_PACKAGES` 并引导用户开启“允许安装未知应用”；安装完成后旧进程会被系统结束，因此清理放在新版本启动时。
- 首次安装：应用内/文档提示用户自行前往 GitHub Releases 下载最新 APK。

## 8. 协议扩展（`dx-engine-protocol`）

- 新增请求：`wireless_scan`、`wireless_pair {device_id, code}`、`wireless_connect {device_id}`、`wireless_disconnect {device_id}`、`wireless_forget {device_id}`。
- 事件：`wireless_devices_changed`（或复用 `device_changed` 并携带 link 字段）。
- 快照 `devices` 增加可选字段：`link`（usb/lan）、`paired`、`ip`、`ports`；`Feature::WirelessLan`。
- 保持协议 1.0 + 能力位（旧对端按未知能力降级），在 `docs/ENGINE_PROTOCOL.md` 补请求目录。
- `ui_snapshot` 的 `devices` 字段与前端现有形状一致：`{id, name, meta, state, link, paired}`。
- UI 兼容桥 `ActName` 新增：`SelectDevice`、`WirelessScan`、`WirelessPair`、`WirelessConnect`、`WirelessDisconnect`、`WirelessForget`。

## 9. 分阶段任务（对应任务树）

| 阶段 | 内容 |
| --- | --- |
| 阶段 0 | 方案定稿：本文档（中英）+ 任务树 |
| 阶段 1（先做，仅前端） | 1.1 展开栏无线模式结构、状态标签与按钮；1.2 行内配对码输入与模拟校验；1.3 构建预览、截图，等用户审核 |
| 阶段 2（电脑端后端） | 2.1 `dx-lan` 发现/配对/token；2.2 端口高级选项（settings + 设置-设备页）；2.3 监听地址参数化与鉴权；2.4 引擎无线服务与协议扩展；2.5 真实设备列表接线、删除预览数据、`find_device_pinned`；2.6 安装器防火墙规则与诊断端口检查；2.7 电脑端测试与 USB 回归 |
| 阶段 3（安卓端） | 3.1 无线连接页；3.2 UDP 发现与配对握手；3.3 StreamClient/InputClient 可配置 host/port 与 token；3.4 检查更新与应用内下载；3.5 PackageInstaller 安装与安装包清理；3.6 JVM 测试与清单权限 |
| 阶段 4（联调与真机） | 4.1 同 Wi-Fi 配对→投屏→触控；4.2 重连/断开/忘记/多设备/多网卡/热点/Tailscale；4.3 无 adb 环境与安全测试；4.4 端口高级选项与 USB 回归；4.5 门禁与真机报告 |
| 阶段 5（文档与发布） | 5.1 更新 ENGINE_PROTOCOL、使用说明/FAQ、README；5.2 开发日志/CHANGELOG、版本号与发布说明；5.3 发布 3.5.0（pre-release）并检查 GitHub Release |

## 10. 验收标准

- 同一 Wi-Fi 下：手机打开 DroidExtend → 无线连接 → 电脑展开栏出现该设备 → 输入 6 位配对码 → 点连接 → 开始投屏成功，触控可用；全程不插 USB、不开无线调试、不启动 adb。
- 断开后重连不需要重新配对；忘记设备后需重新配对；错误配对码被拒绝并限流。
- 多台手机、多网卡、热点、Tailscale 手动 IP 场景可用；校园网隔离时给出明确提示。
- 设置→设备页修改端口后，新会话使用新端口且 USB 模式正常；默认值不变。
- 安卓端检查更新可发现新版本、应用内下载并调起安装，更新后安装包被自动删除。
- 未配对设备连接被拒绝；日志不含 token/配对码；`cargo fmt --all -- --check`、`cargo clippy --offline --workspace --all-targets -- -D warnings`、`cargo xtask check` 全过；USB 模式回归通过。

## 11. 安全模型

- 只监听局域网接口，不监听公网、不做 UPnP 端口映射。
- 6 位配对码：120 s 有效、错 5 次作废、可刷新；配对用 HMAC 挑战-响应，不在网络传明文配对码；token 用配对码派生密钥加密传输。
- 连接鉴权：视频握手 token 校验；触控 TouchAuth（secret = token，`AuthMode::Strict`）；失败限流。
- token 存储：电脑端 `wireless.json` 仅当前用户目录；手机端 SharedPreferences；不写日志、不写 URL。
- 不执行任意命令；新代码用 Rust（AGENTS 规则）；不打包第三方 zip 的脚本/exe/旧 APK/MITNC-1.0 许可。

## 12. 风险与对策

| 风险 | 对策 |
| --- | --- |
| 路由器客户端隔离/广播被拦 | 手机端「无线连接」页手动输入电脑地址（电脑展开栏显示本机地址）；提示开热点或 Tailscale |
| Windows 防火墙拦截 | 安装器加入站规则（TCP 视频/触控、UDP 发现，专用网络）+ 首次提示；诊断工具检查 |
| 手机省电杀后台 | 前台服务 + 常亮（扩展现有 KeepAlive 机制） |
| 局域网内他人误连/嗅探 | 限时配对码 + HMAC 挑战响应 + token 鉴权 + 错误限流 |
| 多网卡选错 IP | 以收到广播的源 IP 为准；手机端手动 IP 兜底 |
| 端口被占用/冲突 | 设置页校验 + 诊断提示占用进程；可自定义端口 |
| GitHub 不可达 / 下载失败 | 检查更新静默失败；下载失败提示可重试，不影响投屏 |
| 系统安装权限被拒 | 引导开启“允许安装未知应用”；失败回退为打开浏览器到 GitHub Release |
| 安卓版本差异 | 纯 Java + PackageInstaller（API 21+）；JVM 测试覆盖协议/版本比较/解析 |

## 13. 已确认的决策

- 无线连接采用方案二（局域网直连），不实现 adb 无线调试。
- 配对在首页设备展开栏中进行；手机显示 6 位配对码，电脑输入（推荐方案）。
- 端口：默认不改动，设置→设备页增加“高级：监听端口”自定义选项。
- 检查更新：应用内直接下载并安装，更新后自动删除安装包。
- 先改 UI（阶段 1），等审核后再改后端；APK 用户自行前往 GitHub 下载。
- 电脑端不要求手动输入 IP：同局域网由发现自动获知电脑地址；电脑展开栏只显示本机地址（可复制）供手机跨网时输入，手动 IP 输入只在手机端「无线连接」页。
- 其余按推荐：UDP 广播发现（无新依赖）；默认端口 27183/27184/27185；无线模式“开始投屏”先启动监听等待手机连接；协议保持 1.0 + 能力位。
