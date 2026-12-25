# 无线局域网直连（方案二）阶段 2–4 验收报告

2026-12-26。依据 [WIRELESS_LAN_PLAN.md](WIRELESS_LAN_PLAN.md)（[English](WIRELESS_LAN_PLAN.en.md)）执行。

**结论**：阶段 1（UI 原型，已审核）、阶段 2（电脑端后端）、阶段 3（安卓端）与阶段 4（联调与真机）完成到 p4-5；按用户决定**不做阶段 5**（不升版本号、不发版）。版本号保持 3.4.0。

## 1. 交付内容

### 1.1 新 crate 与协议

| 项 | 内容 |
| --- | --- |
| `rust/dx-lan/` | 仅依赖 std 与 `dx-core`：UDP 发现（默认 27185）、6 位一次性配对码（120 s 有效、错 5 次锁定）、HMAC-SHA256 挑战响应、32 字节随机 token、XOR 密钥流封装的 token 传输、`wireless.json` 原子写（损坏回退空）。消息：`announce` / `ack` / `pair_request` / `pair_ok` / `pair_fail` / `forget_request` / `forget_ok`。 |
| `rust/dx-core/src/crypto.rs` | `sha256`、`hmac_sha256`、`constant_time_eq`、`hex_encode`、`hex_decode`。 |
| 端口 | 视频 TCP 27183、触控 TCP 27184、UDP 发现 27185；可在设置中改（1024–65535、互不相同）。 |
| 视频鉴权 | `DXH1 <hz>\n` 之后增加 `DXA1 <64 位小写十六进制>\n`；缺失 / 超时 / 过长 / 不匹配均拒绝并限流（同 IP 5 秒 5 次失败暂停 10 秒）。`auth_token=None` 时与旧行为逐字节相同。 |
| 触控鉴权 | `AuthMode::Strict` + token 挑战响应（`AUTH_ACTION=7`，nonce → 4 条 proof）。USB 模式保持 127.0.0.1 与原行为。 |

### 1.2 电脑端

- **设置**：`link`（`usb` / `wifi`）与 `host_port` / `touch_port` / `lan_port`，`KNOWN_KEYS` 51 → 55；设置 → 设备页「高级：监听端口」。
- **引擎**：`rust/dx-engine/src/wireless.rs`（`LanService` 生命周期、配对 / 忘记、设备 JSON、错误文案）；`app.rs` 的 snapshot 增加 `link` / `selected` / `devices` / `wireless`，新增 7 个 `ui_act`：`selectLink`、`selectDevice`、`wirelessScan`、`wirelessPair`、`wirelessConnect`、`wirelessDisconnect`、`wirelessForget`（`ACT_NAMES` 30 → 37、`SET_FIELD_NAMES` 33 → 36）；无线会话 `build_wireless_session`（监听 0.0.0.0 + token 鉴权，触控 bind 0.0.0.0）。
- **前端**（`rust/dx-shell/web/app.js` + `style.css`）：删除设备 / 无线预览假数据，接入 `snapshot.devices` / `link` / `wireless` 与 7 个新 act；设备弹层（附近的无线设备、已配对、配对码输入、连接 / 断开 / 忘记确认、本机地址复制）、端口高级设置。websim 136/136 通过。
- **安装器**：`DroidExtend LAN` 入站防火墙规则（放行 `DroidExtend.Engine.exe`），卸载删除；`rust/dx-device/src/diagnose.rs` 新增 UDP 27185 占用检查与三个端口的诊断行（自身监听不误报），端口从设置读取。
- **测试**：dx-lan 25 项；dx-session / dx-input / dx-protocol 合计 349 项（含无线鉴权 / 触控 bind 新测试）；dx-engine 163 项；dx-device 263 项；dx-core stage1_contract 更新为 55 键。

### 1.3 安卓端

- **无线**：`LanClient`（UDP 27185 线程；每 1.5 s announce 到 255.255.255.255 + 各网卡定向广播 + 已配对 / 最近 ack 的单播兜底 + 手动目标；配对会话；SharedPreferences 持久化）、`LanProtocol`、`WirelessActivity`（配对码大卡 + 倒计时、附近的电脑、已配对电脑、手动添加电脑、UDP 状态行）。
- **连接**：`StreamClient` / `InputClient` 可配置 host / port / token（`DXA1` 行、触控 secret）；`MainActivity` 的 `wireless=true` 路径不走 adb / 127.0.0.1，断开 / 忘记后自动回 WirelessActivity。
- **应用内更新**：`AppUpdater`、`UpdateActivity`、`UpdateParser`、`UpdateInfo`、`UpdateResult`、`UpdateSemver`、`UpdateChecksum`（检查更新、下载到 `cacheDir/updates/`、SHA-256 校验、PackageInstaller 会话安装、安装包清理）；`详细设置 → 关于 → 检查更新` 打开该页。
- **UI 改版（1D）**：全屏（隐藏系统栏、无黑边）；HUD 去掉“采集 / 发送”等前缀；详细设置按电脑端风格（分组卡片、标签列、Material 复选框 / 单选）；入场 / 齿轮面板 / 模式切换 / HUD 更新动画；`详细设置 → 无线连接` 段读取 `LanClient` 实时状态（本机名称、配对码、已配对电脑），按钮进入无线连接页。
- **测试**：`android/test/LanProtocolTest.java`（110 项）接入 `xtask build apk` 的 `JVM_SUITES` 与 `.github/workflows/ci.yml`；`android/test/UpdateLogicTest.java`（121 项）需要 `org.json`，只在手工 classpath 下运行。

## 2. 真机验收（2026-12-26 04:31–04:55）

环境：PC 以太网 172.20.76.252 ↔ Xiaomi 24091RPADC（d1de99c4）Wi‑Fi 172.20.153.186，同一校园网。预览实例 `D:\dx_bench_runs\ui_preview\run`（dx-app + dx-engine 3.4.0）。

| 项目 | 结果 | 证据 / 说明 |
| --- | --- | --- |
| UDP 发现（广播） | 未收到 ack | 本网段（/18 校园网）广播不可达；属于已知风险。 |
| 发现（手动地址 + 单播） | 通过 | 手机「手动添加电脑」输入 `172.20.76.252:27185` 后立刻出现 DESKTOP-C8BFGFF / 版本 3.4.0；配对后记住地址并周期单播。 |
| 配对 | 通过 | 手机 6 位码 → PC 输入 → 日志「无线配对成功，已保存这台手机的访问令牌。」toast「已配对：24091RPADC」；手机显示绿色“已与「DESKTOP-C8BFGFF」配对成功”。 |
| 配对竞态修复 | 通过 | `LanClient.handlePairRequest` 状态转换放入 `synchronized (pairLock)`，1 s ticker 不再读到 active=false 而 outcome 为空。 |
| 连接 / 投屏 | 通过 | PC 开始投屏 → 监听 27183 / 27184 → 手机连上 → 2560×1600@60 NVENC VBR Q20 40 Mbps（镜像）；`first frame rendered to the surface`；采集 60–61 fps / 手机 60–61 fps / 上屏 19–24 ms。 |
| 端口 | 通过 | TCP 27183、27184 均 Established（`172.20.76.252:27183↔172.20.153.186:45982`、`27184↔55552`）。 |
| 触控 | 通过 | `adb shell input tap 1600 1068` → PC 光标 (976,350) → (448,91)；`input swipe 900 800 1500 1200 400` → (964,718)。 |
| 断开 | 通过 | PC「断开」→ 日志「触摸通道已断开 / 触摸通道已停止 / native 采集已停止: 帧 10565, 字节 24899818, dropped 0 / 会话已停止 / 已停止：虚拟屏从桌面摘下，驱动保持就绪」；手机约 1 s 退回 WirelessActivity 显示「未连接」。 |
| 忘记 | 通过 | PC 确认忘记 → 日志「已忘记这台无线设备，并删除了本机保存的访问令牌。」toast「已忘记：24091RPADC」，设备变「未配对」；手机自动退出，已配对列表清空，附近电脑变「未配对」。 |
| 重装后保留配对 | 通过 | `adb install -r` 后配对记录仍在；手机点「连接」→ PC 开始投屏后自动连上并 `first frame rendered`。 |
| 重新配对 | 通过 | 忘记后用新码 712 589 配对成功（04:50:02）→ 再连接投屏通过。 |
| 设置页实时状态 | 通过 | `详细设置 → 无线连接` 显示 24091RPADC / 配对码 未开始 / 已配对电脑 DESKTOP-C8BFGFF；按钮进入 WirelessActivity。 |
| 应用内更新 UI | 部分通过 | UpdateActivity 能显示当前版本与 3.4.0 发布说明；下载在手机网络被 GitHub 资产域名断流（`unexpected end of stream`，网络原因），未在真机完成下载 → 校验 → 安装 → 清理全链路；失败提示正常、不崩溃。 |

## 3. 门禁与产物

- 门禁（2026-12-26）：`cargo fmt --all -- --check` PASS；`cargo clippy --offline --workspace --all-targets -- -D warnings` PASS；`cargo xtask check` → **PASS（57 suites；1736 passed；0 failed；6 ignored）**；`cargo xtask verify-version` PASS（3.4.0，versionCode 87，39 literals）；`cargo xtask build apk` / `build engine` / `build installer` exit 0；`cargo test -p xtask --offline` 89 + 27 + 20 passed。
- 产物：

| 文件 | 大小 | SHA-256 |
| --- | --- | --- |
| `dist/DroidExtend.apk` | 236,249 B | `5c935b9c221fcb7202d6baf165c421675ec16486739f66215c3c30420ccee28a` |
| `dist/dx-app-3.4.0.exe` | 3,106,816 B | `39c04a38f7cdfa788aa205fbdf84c046928660c2e373387d3a88c60ad3610527` |
| `dist/dx-engine-3.4.0.exe` | 6,392,832 B | `a4a97af109612726a43d6c2b88cef8ac45bf377fa6b9fd512d041dd8ec11b9d0` |
| `dist/DroidExtend-Setup-3.4.0.exe` | 29,037,594 B | `5e5b4d32d9f7d909746b6f99f189bebc9e3d7da541382960508a55c0dfe26cc1` |

## 4. 已知限制与未覆盖

- **同网段广播发现**：真机只在“手动地址 + 单播兜底”路径验证通过；同一 /24 下纯广播发现未实测（手机侧已向 255.255.255.255 与各网卡定向广播地址发送）。
- **多设备 / 多网卡 / 热点 / Tailscale**：由单元测试与手动地址路径覆盖，未在真机逐一验证。
- **应用内更新下载安装**：受手机网络访问 GitHub 资产域名断流限制，真机只验证到检查更新与失败提示；下载、校验、安装、清理逻辑由 `UpdateLogicTest`（121 项，手工 JVM）覆盖。
- **扩展模式**：切换虚拟显示驱动需要管理员；本轮预览引擎非管理员，真机投屏用镜像模式验证。
- **UpdateLogicTest 未进 xtask**：需要 `org.json`（Android 内置，JVM 无），仅手工 classpath 运行。

## 5. 证据位置

- PC 截图：`D:\dx_bench_runs\ui_preview\lead_pc*.png`（设备弹层、配对输入、已配对、投屏 HUD、日志）。
- 手机截图：`D:\dx_bench_runs\phone_ui\wl-*.png`、`lead_settings_wireless_live*.png`、`lead_wireless_via_settings.png`。
- 构建 / 门禁日志：`D:\dx_bench_runs\build_apk_final2.log`、`build_engine_final.log`、`build_installer_final.log`、`xtask_check_final2.log`、`verify_version_final.log`。
- 安装器防火墙 / 诊断证据：`D:\dx_bench_runs\fw_test\`。
