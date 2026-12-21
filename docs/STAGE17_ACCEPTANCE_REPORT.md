# DroidExtend 3.3.0 阶段 17 验收报告：主界面实时指标与采集显卡切换、触摸关闭卡顿修复、Android 自动退出与 NVIDIA 控制面板说明

## 修复了什么

- **主界面实时指标与采集显卡**：主界面不再空白或只显示 `-`；投屏时显示「采集 N fps · 发送 N Mbps · 手机 收 N fps / 显示 N fps · N ms」（口径与 2.4.9 一致），采集启动后显示实际采集显卡（如 `\\.\DISPLAY1 · NVIDIA GeForce RTX 5070 Laptop GPU`）并写日志「采集显卡: …」。
- **切换采集显卡**：设置 →「设备」→「采集与触控」新增「采集显卡」下拉（自动 / 各块可用显卡），下次开始投屏生效；多显卡时按所选显卡筛选采集输出，不再歧义回退 gdigrab；目标显卡没有可用输出时给出明确提示。
- **关闭触摸反控后点按安卓屏卡约 1 秒**：`tcp:27184` 的 adb reverse 只在触摸开启时维护；关闭期间点按不排队、不重连风暴、不补发；Android 端连接/写入失败时清空输入队列。
- **AMD 核显 + AMF 编码采集无画面**：ddagrab 的 D3D11 硬件帧按同卡/跨卡正确转换为 AMF 接受的 NV12（跨卡分别初始化采集与编码设备），AMD Radeon 610M + `hevc_amf` 也能走 ddagrab 并正常出画面。
- **主界面采集显卡跟随所选/实际**：投屏前按设置与编码器推算（软件采集显示「gdigrab（软件采集）」，自动按编码器选卡）；投屏中显示实际采集卡并立即跟随切换。
- **Android 断开连接或停止投屏后 5 秒自动退出**：新增设置项（默认开启，可关闭）；主机停止投屏或连接断开后 5 秒手机 App 退回后台；从未连接成功或投屏中不触发。
- **NVIDIA 控制面板识别虚拟屏（说明）**：NVIDIA/AMD 控制面板只枚举接在 GPU 物理输出口并完成 I2C/EDID 握手的显示器；MttVDD 是 IddCx 软件虚拟显示，无法出现在 NVIDIA 控制面板；替代方案（Windows 设置 / 自定义分辨率 / EDID 诱骗器）已写入 README、使用说明与更新日志 FAQ。
- **许可证改为 MITNC-1.0**：项目自有代码自 3.3.0 起采用 MITNC-1.0（MIT + NO CLAUDE，SPDX `LicenseRef-MITNC-1.0`；源码可用、非 OSI 开源；Anthropic, PBC 及其关联方不在授权范围）；第三方组件保留各自许可。已同步 `LICENSE`、`第三方组件许可.txt`、Cargo `license-file`、README、应用内文案与 APK 条款。

> - 报告日期：2026-12-22
> - 基线：3.2.2（versionCode 82）→ 目标版本：3.3.0（versionCode 84；APP_DATE=2026-12-22）
> - 验收状态：**条件 PASS（用户实测确认；按用户要求停止测试后直接发版）**——用户 m76131 四项反馈与 m77937 三项追加反馈均已实现；门禁全绿（fmt / clippy / 39 suites / 1492 passed / 0 failed / 4 ignored / verify-version / 英文 locale 28 passed）、`verify_330b.py` 46/46、全量镜像 e2e 163/163、17b AMF+AMD 真机实测与 Android 自动退出探针通过、用户 m78702 真机确认「实测正常了 不要再测试了」；按用户要求未重跑 40 分钟稳定性，未另派独立 verifier，直接发版（m78913）；另按用户 m79020 要求将项目自有代码许可改为 MITNC-1.0 并重建 APK / exe / Setup（门禁于 03:11 复跑通过）。
> - 英文版：[Stage17-AcceptanceReport-en.md](Stage17-AcceptanceReport-en.md)
> - 证据索引：[docs/evidence/stage17/EVIDENCE-INDEX.md](evidence/stage17/EVIDENCE-INDEX.md)；归档包 `dist/Stage17-Evidence-and-Release.zip`
> - 说明：`dist/Stage17-AcceptanceReport-{zh,en}.md` 与 ZIP 为发布时快照，发布后不改写；`docs/STAGE17_ACCEPTANCE_REPORT*.md` 在发布后回填 §5.2 与发布后事实。

## 1 结论与范围

### 1.1 总体判定

3.3.0 围绕用户 2026-12-21 的四项反馈（m76131：主界面指标与采集显卡、切换采集显卡、关闭触摸反控点按卡约 1 秒、NVIDIA 控制面板识别虚拟屏）与三项真机追加反馈（m77937：AMD 核显 + AMF 采集无画面、主界面采集显卡未跟随、Android 断开后自动退出）完成修复。采集/编码、触摸、显示拓扑、协议、更新链与 3.2.2 保持一致；`settings.json` 旧键全部保留，APK versionCode 84 可覆盖安装旧版。此外按用户 m79020 要求，项目自有代码许可自 3.3.0 起改为 MITNC-1.0（MIT + NO CLAUDE；源码可用、非 OSI 开源；Anthropic, PBC 及其关联方不在授权范围），第三方组件保留各自许可；因此重建了 APK（`Terms.java` 内嵌条款）、exe（内嵌许可/关于/隐私/使用说明文案）与 Setup。

### 1.2 用户反馈对照表

| # | 用户反馈 | 实现 | 证据 | 结论 |
|---|---|---|---|---|
| 1 | 本端采集显卡/帧率/延迟不显示（m76131） | `gui.rs` 每次快照实时读 `SessionHandle::snapshot()`（`capture_fps`、`capture_mbps`、`shown_fps`/`latency_ms`）；`CaptureStarted.gpu` / `CaptureSnapshot.gpu` 记录实际采集卡并写日志「采集显卡: …」 | `verify_330b` A：`采集 120 fps · 发送 0.8 Mbps · 手机 收 119 fps / 显示 116 fps · 13 ms`；`quick17b`：`采集 61 fps / 发送 6.4 Mbps / 手机 60 fps / 上屏 21 ms` | **PASS** |
| 2 | 切换采集显卡（m76131） | `capture_gpu` 设置（空=自动，`<adapter>|<GPU 名>`）、`captureGpu` 字段与下拉；`try_start_native` / `try_start_ddagrab` 按显式 adapter 过滤，目标无输出时报明确错误 | `verify_330b` B：`1|AMD Radeon(TM) 610M` 跳过 native → ddagrab AMD 出画面 117fps/48.9Mbps/120/120/20ms；C：UI 选择持久化；`quick17b`：AMD + `hevc_amf` 出画面 | **PASS** |
| 3 | 关闭触摸反控时点按安卓屏卡约 1 秒（m76131） | 仅触摸开启时维护 `tcp:27184` reverse（`session_reverse_mappings`、`PrepareOptions.touch_enabled`、`AdbLinkManager::with_touch_flag`）；运行中开关触摸同步增删；Android `InputClient` 失败路径 `queue.clear()` | A/B（`touch-ab`）：reverse 在 + 点按 20 次 → 10 次 behind（约 2040 ms）；去掉 27184 reverse + 点按 20 次 → 0 behind（120fps/15ms）；`verify_330b` A/C：12 次点按 0 behind；keep-link 重连后仍仅 27183 | **PASS** |
| 4 | NVIDIA 控制面板识别虚拟屏（m76131） | 调研确认：控制面板只枚举 GPU 物理输出口且经 I2C/EDID 握手的显示器；MttVDD 属 IddCx 软件虚拟显示，无法出现在面板；替代方案写入 README / manual / changelog FAQ | README、`manual_zh/en.txt`、`changelog_zh/en.txt` 已更新（见 `repo/`） | **说明项完成**（平台限制，非软件缺陷） |
| 5 | AMD 核显 + AMF 编码采集无画面（m77937） | `dx-media/src/ffmpeg.rs`：同卡 AMF 加 `-vf hwdownload,format=bgra,format=nv12,select=gt(n\,0)`；跨卡 `-init_hw_device d3d11va=cap:N -init_hw_device d3d11va=enc:M -filter_hw_device cap`（NVENC 跨卡 `cuda=enc:0`）；4 个新单测 | `quick17b`：`capture_gpu=1|AMD Radeon(TM) 610M` + `encoder=hevc_amf` + mirror 60 → 日志「ddagrab 采集已开始 2560x1600@60」「编码器 hevc_amf / 采集 ddagrab」「采集显卡: AMD Radeon(TM) 610M」「first frame rendered」，`停止: 帧 521，dropped 0`；用户实测确认 | **PASS** |
| 6 | 主界面采集显卡未跟随所选/实际（m77937） | `parse_capture_gpu` / `capture_label_from_settings` / `capture_label_from_live`；投屏前按设置与编码器推算，投屏中按实时采集信息显示 | `quick17b`：投屏前「虚拟显示器 - · AMD Radeon(TM) 610M」，投屏中「`\\.\DISPLAY1` · AMD Radeon(TM) 610M」；截图 `quick17b/01_main_before.png`、`02_main_stream.png` | **PASS** |
| 7 | Android 断开连接或停止投屏后自动退出（m77937） | `Prefs.AUTO_EXIT` 默认 true；`MainActivity` `AUTO_EXIT_DELAY_MS=5000`；`onLinkLost()` 在曾连接成功后连接错误时安排退出，`streaming=true` 或开关关闭取消，从未连上不触发；设置页复选框 | `autoexit` T1：主机停止投屏后 5.41 s / 5.43 s 手机退到后台，logcat「auto  连接断开 5 秒，自动退出」；设置页截图 `probe/phone_settings.png` / `phone_settings_off.png`；用户实测确认 | **PASS** |
| 8 | 许可证改为 MITNC-1.0（m79020） | 项目自有代码改用 MITNC-1.0（`LICENSE`、Cargo `license-file`、`第三方组件许可.txt`、README、应用内 about/privacy/manual/changelog、`app.js`、`Terms.java` 全部同步）；第三方组件许可不变 | `LICENSE`、`第三方组件许可.txt`、`repo/` 快照；重建日志 `build/build_*_330d.log` | **完成**（非功能项，用户指定） |

### 1.3 DoD 对照表

| # | 验收项 | 状态 | 证据 |
|---|---|---|---|
| 1 | 主界面实时显示采集 fps / 发送 Mbps / 手机收·显示 fps / 上屏 ms，未投屏保持 `-` | 完成 | §1.2-1、§3.2、§3.4 |
| 2 | 主界面显示采集显卡，投屏前按设置推算、投屏中按实际采集卡跟随 | 完成 | §1.2-1/6、§3.4 |
| 3 | 设置页「采集显卡」下拉（自动 / 各卡）持久化，下次投屏生效，支持 NVIDIA 与 AMD 双卡 | 完成 | §1.2-2、§3.2 B/C |
| 4 | 显式指定 adapter 时按卡筛选采集输出；目标无可用输出给明确错误；自动模式行为不变 | 完成 | §2.2、`verify_330b` B、单测 |
| 5 | 触摸关闭时不维护 27184 reverse；运行中开关触摸、keep-link 重连、shutdown 均正确增删 | 完成 | §1.2-3、§3.2 C |
| 6 | 触摸关闭期间点按不卡顿（0 behind）、不排队、不重放；Android 失败路径清队列 | 完成 | §3.2 A/C、`touch-ab` A–E、`InputClient.java` |
| 7 | ddagrab + AMF（同卡/跨卡）与 NVENC 跨卡参数正确，AMD 610M + `hevc_amf` 出画面 | 完成 | §2.4、§3.4、4 个新单测 |
| 8 | Android 5 秒自动退出：默认开启、可关闭、从未连接/投屏中不触发、onDestroy 取消 | 完成 | §2.5、§3.5、`MainActivity.java`/`Prefs.java` |
| 9 | NVIDIA 控制面板限制与替代方案写入文档（README / manual / changelog / notes / 报告） | 完成 | §1.2-4、`repo/README.md` 等 |
| 10 | 版本与产物：3.3.0 / versionCode 84 / `APP_DATE=2026-12-22`；exe、APK、Setup 冻结 | 完成 | §1.4、`build/ARTIFACTS.txt` |
| 11 | 门禁：fmt / clippy / workspace tests / verify-version / 英文 locale | 通过（39 suites / 1492 passed / 0 failed / 4 ignored；verify-version PASS 3.3.0/vc84/24 literals；EN `stage7_cli` 28 passed；许可改动后 03:11 复跑通过） | §3.1、`gates/` |
| 12 | 真机功能探针 `verify_330b.py` | 46/46 PASS（exe `fcdebe87…` + APK vc83） | §3.2、`verify/` |
| 13 | 全量镜像 e2e | 163/163 PASS（exe `fcdebe87…` + APK vc83；mirror60 47、mirror30 24、mirror120 24、auto 26、ui 20、minor1 22） | §3.3、`e2e/` |
| 14 | 17b 真机实测（AMD + AMF、主界面采集显卡） | 通过（exe `C89D4D64…` + APK vc84） | §3.4、`quick17b/` |
| 15 | Android 自动退出探针 T1 | 通过（5.41 s / 5.43 s，两次一致） | §3.5、`autoexit/` |
| 16 | 用户真机确认 | 用户 m78702 确认三项 17b 修复正常并停止测试 | §3.6 |
| 17 | 40 分钟 GUI 稳定性 | 未重跑（按用户要求停止测试；沿用阶段 13 提前结束记录，不声明 PASS） | §3.7 |
| 18 | 独立 verifier 复核 | 未派发（按用户要求停止测试并直接发版，m78913）；本报告与证据归档如实记录 | §3.7、§5.1 |
| 19 | 发布 3.3.0（6 资产、正式版）与 CI | 已发布 v3.3.0（release id `491732746`，6 资产全部 `uploaded`，CI run `50881730337` success），见 §5.2 | §5.2 |
| 20 | 发布后回填（§5.2、release-record、证据归档） | 已回填 docs 侧（§5.2、`docs/evidence/stage17/release/release-record.md`、开发日志 §83.3、CHANGELOG §83.3）；dist 快照与 ZIP 未改写 | §5.2 |
| 21 | 项目许可改为 MITNC-1.0 并同步全部文案/清单，重建 APK/exe/Setup（m79020） | 完成 | §2.7、§1.4、`build/ARTIFACTS.txt` |

### 1.4 交付物

- **产品**：`dist/dx-app-3.3.0.exe`（5,668,352 B，SHA-256 `219a782a61cefd238fcfc992d5925ee62ba1d0449a99051d190c428ffb71187b`；已复制 `stage17\DroidExtend.exe` 与 `stage11-e2e\stage\DroidExtend.exe`）、`dist/DroidExtend.apk`（162,083 B，versionCode 84 / 3.3.0，SHA-256 `d34c8763cf354c1fc1dfe9d6c14d6814167a7a502813ea79d31bb3c2ecf4907c`；已 `adb install -r` 到手机 `d1de99c4`）、`dist/DroidExtend-Setup-3.3.0.exe`（28,378,688 B，SHA-256 `430cbc9427981d62232c518b5b3a87ce21addfabb7c25cbd156e42bc54b4464a`；内嵌最终 exe、APK vc84 与定稿 README/LICENCE；已冻结，不再重建）。
- **代码**：修改 58 个已跟踪文件（`repo/` 快照，含 `LICENSE`、`第三方组件许可.txt`、12 个 Cargo 清单、应用内文案、`Terms.java` 与 Android 源），涵盖 `rust/dx-app`（`cli/gui.rs`、`cli/session.rs`、`cli/device.rs`、`cli.rs`、assets、测试）、`rust/dx-device`（`reverse.rs`、`prepare.rs`、测试）、`rust/dx-media`（`ffmpeg.rs`、`capture.rs`、`types.rs`、`lib.rs`）、`rust/dx-session`（`capture.rs`、`keep_link.rs`、`media_source.rs`、`session.rs`）、`rust/dx-core`（`settings.rs`、`version.rs`、测试）、`rust/dx-shell`（`bridge.rs`、`web/app.js`）、`android/`（`MainActivity`、`Prefs`、`InputClient`、`StreamClient`、`AndroidManifest.xml`、`Terms.java`）、`tools/installer/DroidExtend.iss`、README / 开发日志 / CHANGELOG。
- **文档**：本报告中英两份（`dist/` 快照与 `docs/` 回填版）、`dist/notes-3.3.0.release.md`（中英双语）、README / README.en、开发日志 / CHANGELOG.en §83、应用内 changelog 与 manual（中英）、`LICENSE`（MITNC-1.0）。
- **证据**：`docs/evidence/stage17/`（完整文件清单与字节数见 `EVIDENCE-INDEX.md`）与 `dist/Stage17-Evidence-and-Release.zip`（哈希见 §5.2）。

## 2 实现要点

### 2.1 主界面实时指标与采集显卡

- `HostBackend::snapshot` 每次实时读取 `SessionHandle::snapshot()`，按 2.4.9 口径输出 `采集 %.0f fps · 发送 %.1f Mbps · 手机 收 %.0f fps / 显示 %.0f fps · %.0f ms`；`stats_age >= 6000 ms` 时手机侧指标回落 `-`；未投屏保持 `-`。
- `dx-media` 的 `CaptureStarted.gpu`、`dx-session` 的 `CaptureSource::gpu_used` 与 `CaptureSnapshot.gpu` 记录实际采集卡；GUI 写日志「采集显卡: …」。
- `gui.rs`：`parse_capture_gpu`、`capture_gpu_value`、`gpu_choice_list`、`capture_label_from_settings`、`capture_label_from_live`；投屏前按设置/编码器推算（非硬件或 gdigrab →「gdigrab（软件采集）」；显式 adapter → 对应卡名；自动 → 按编码器 preferred_vendor 选卡，否则第一张），投屏中优先实时采集卡，切换后立即跟随。

### 2.2 采集显卡设置与 adapter 过滤

- `dx-core/settings.rs` 新增 `capture_gpu`（空 = 自动；值 `<adapter>|<GPU 名>`；`KNOWN_KEYS` 49、`FROZEN` 44 不变）；`SET_FIELD_NAMES` 加 `captureGpu`；`app.js` 设备页新增下拉（`LISTS.captureGpu`）并持久化；下次开始投屏生效。
- `dx-media`：`try_start_native` / `try_start_ddagrab` 在显式 adapter 时只从该卡输出中挑选（`detect_ddagrab_adapters`、`adapter_has_native_output`）；目标无输出时返回明确错误；`Auto` 链与默认「自动」行为不变。

### 2.3 触摸关闭卡顿与动态 reverse

- 根因：固定建立 `tcp:27183` + `tcp:27184`；触摸关闭时主机不监听 27184，但手机 `InputClient` 连接被 adbd 接受，点按写失败（Broken pipe）后重连拖住 adb/USB 约 2 秒（≈`AUTH_CHALLENGE_TIMEOUT_MS=2000`），视频隧道卡 2 秒后 `StreamClient` 因 `STALE_SKIP_US=120000` 触发 `skipToNextKey`，表现为卡约 1 秒。
- 修复：`dx-device/src/reverse.rs` 新增 `session_reverse_mappings(host_port, touch_port, touch)`、`PrepareOptions.touch_enabled`（默认 true）、`AdbLinkManager::with_touch_flag(Arc<AtomicBool>)`；`cli/session.rs` 接入；`gui.rs` 运行中切换触摸同步 add/remove 27184，keep-link 重连按实时开关重建，shutdown 仍清两条；Android `InputClient.java` 在连接/写入失败路径 `queue.clear()`。
- 边界：关闭期间点按不入队、重新开启不补发；开启瞬间可能残留 1 次 stale Broken pipe（良性）。

### 2.4 ddagrab + AMF / NVENC 跨卡

- `rust/dx-media/src/ffmpeg.rs`：同卡 AMF 加 `-vf hwdownload,format=bgra,format=nv12,select=gt(n\,0)`；跨卡 `-init_hw_device d3d11va=cap:N -init_hw_device d3d11va=enc:M -filter_hw_device cap`（NVENC 跨卡 `-init_hw_device cuda=enc:0`）；不同尺寸下载后缩放再转 NV12。
- 新增 4 个单测：`ddagrab_amf_same_adapter_downloads_and_converts_to_nv12`、`ddagrab_amf_cross_adapter_uses_capture_and_encoder_devices`、`ddagrab_nvenc_cross_adapter_uses_cuda_encoder_device`、`ddagrab_amf_different_size_downloads_scales_and_converts`。

### 2.5 Android 自动退出

- `Prefs.AUTO_EXIT="auto_exit"` 默认 true；`MainActivity` `AUTO_EXIT_DELAY_MS=5000`；`StreamClient` 记录 `everConnected`/`linkLostNotified`；`onLinkLost()` 安排 5 秒后退出，`streaming=true` 或开关关闭则取消，从未连接成功不触发；`onDestroy` 取消计时；日志「auto  连接断开 5 秒，自动退出」；设置页新增复选框（中英）。

### 2.6 NVIDIA 控制面板说明

- 结论：NVIDIA/AMD 控制面板只枚举接在 GPU 物理输出口（HDMI/DP）并完成 I2C/EDID 握手的显示器；MttVDD 属 IddCx 软件虚拟显示，无法出现在 NVIDIA 控制面板；RTX HDR / RTX Video / 数字振动 / G-SYNC / DSR 仅对物理屏生效。替代方案：Windows 设置或本程序自定义分辨率；需要面板功能时用 EDID 诱骗器占用物理口。已写入 README 常见问题、`manual_zh/en.txt` 与 `changelog_zh/en.txt`。

### 2.7 许可证改为 MITNC-1.0

- 用户 m79020 要求将许可证改为 MITNC。采用 MITNC-1.0（MIT + NO CLAUDE，SPDX `LicenseRef-MITNC-1.0`）：对除 Anthropic, PBC 及其关联方以外的所有人授予 MIT 式权利；属源码可用许可，非 OSI 开源；原文版权行改为 `Copyright (c) 2026 Void_Blank (Blank2007)`。
- 落地：`LICENSE`（89 行）、`rust/Cargo.toml` 与 11 个成员 crate 改用 `license-file = "../LICENSE"`、`第三方组件许可.txt` 项目许可段、README/README.en 徽标与说明、`rust/README*.md`、`assets/{about,privacy,manual,changelog}_{zh,en}.txt`、`app.js` 第三方组件许可提示、`android/src/com/droidextend/Terms.java`；第三方组件的 MIT/Apache/BSD/GPL 声明全部保留。
- 因 APK 内嵌条款与应用内文案变化，重建 APK（vc84）、exe 与 Setup；门禁在许可改动后复跑通过（§3.1）。

## 3 验证记录

### 3.1 门禁（最终，vc84）

`D:\probe_test\stage17\run_gates_final.py` → `stage17\gates-final\`（2026-12-22 01:50–01:54；README 定稿与 Setup 构建后于 02:11 复跑确认；MITNC-1.0 许可改动后于 03:11 再次复跑）：fmt exit 0；clippy exit 0；`cargo test --offline --workspace` exit 0 **39 suites / 1492 passed / 0 failed / 4 ignored**（较 3.2.2 的 1473 +19）；`verify-version` exit 0 `PASS (3.3.0, versionCode 84, 24 literals checked)`；`DX_SYSTEM_LANG=en` `stage7_cli` exit 0 **28 passed**。首轮 clippy 曾拦下 `dx-media/src/ffmpeg.rs` 的 `is_none_or`（超出 MSRV 1.74，改 `map_or(true, |e| e == *adapter)`）与 `gui.rs` 一处多余借用 `&lang`（改 `lang`），修复后 fmt/clippy 均 exit 0。证据：`gates/summary.txt`、`gates/tests.log`、`gates/clippy.log`、`gates/fmt.log`、`gates/verify-version.log`、`gates/tests-en-stage7.log`、`gates/gates-license.log`。

### 3.2 真机功能探针 `verify_330b.py` 46/46 PASS

exe `fcdebe87…` + APK vc83，2026-12-21 21:39–21:46（`verify/result.json`、`verify/probe.log`、`verify/{A,B,C}/`）：

- A（自动 / NVIDIA native，mirror 120）：主界面 `采集 120 fps · 发送 0.8 Mbps · 手机 收 119 fps / 显示 116 fps · 13 ms`，采集显卡 `NVIDIA GeForce RTX 5070 Laptop GPU`，日志「采集显卡: NVIDIA…」；reverse 仅 `tcp:27183`；12 次点按 0 behind、无 keyframe 请求、logcat 干净。
- B（`capture_gpu=1|AMD Radeon(TM) 610M`）：日志「所选采集显卡 显卡1 没有原生采集输出，跳过原生采集」→ ddagrab AMD 出画面 `采集 117 fps · 发送 48.9 Mbps · 手机 收 120 fps / 显示 120 fps · 20 ms`，首帧渲染、退出干净。
- C（UI 下拉选 AMD 并持久化 `1|AMD Radeon(TM) 610M`）：下次投屏 ddagrab AMD 出画面（60fps / 40.4 Mbps / 60 / 60 / 21 ms）；运行中开触摸 → reverse 增至 `27183+27184` 且手机 `input channel connected to 127.0.0.1:27184`；关触摸 → reverse 回到仅 `27183`、无 behind；关闭期间点按仅 1 次 stale Broken pipe、无重连风暴；keep-link 断开重连后仍仅 `27183`；重新开启触摸 → reverse 恢复 `27184` 且正常连接；最后关闭触摸持久化并干净退出。

### 3.3 全量镜像 e2e 163/163 PASS

`e2e/e2e-final.log`，2026-12-21 23:00:59–23:06:59（elapsed 359.7 s，exe `fcdebe87…` + APK vc83，证据 `e2e/real-full/`）：mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22。

- attempt2 曾出现 7 项触摸开关检查失败：纯测试坐标问题——3.3.0「设备」页新增「采集显卡」行使触摸复选框下移约 53 px，e2e 旧点击 `(391,273)` 落到下拉上；把 `real11_full.py` 两处坐标改为 `(391,330)` 后 attempt3 全部通过，非产品缺陷。
- minor1 依赖临时移除用户真实计划任务 `\DroidExtend`（已备份 `D:\probe_test\stage17\DroidExtend-task.xml`，经 admin_service `schtasks /Create /XML` 恢复；用户任务 = `"D:\DroidExtend\DroidExtend.exe" gui --minimized --stream`）。
- 专用桌面探索（已放弃，记录教训）：因用户机器前台被提权任务管理器占据、非提权输入被 UIPI 拦截，尝试用 `CreateDesktopW` + `CreateProcessW(lpDesktop=…)` 在专用桌面跑 e2e；输入在干净专用桌面正常（Tk 窗口获前台、点击命中），但 `adb.exe` / `fastboot.exe` 在任何非默认桌面均以 `0xC0000142 STATUS_DLL_INIT_FAILED` 启动失败（`sqlite3.exe` 正常；二者都依赖 `AdbWinApi.dll`），而 DroidExtend 自身需要 shell 出 adb，故方案不可行；最终用 UIAutomation `WindowPattern.Close()` 关闭提权任务管理器后回到默认桌面完成 e2e。未修改产品代码。

### 3.4 17b 真机实测（AMD 核显 + AMF、主界面采集显卡）

`quick17b/`，exe `C89D4D64…`（5,662,720 B）+ APK vc84，2026-12-22 01:10–01:20：`capture_gpu="1|AMD Radeon(TM) 610M"` + `encoder="hevc_amf"` + mirror 60 —— 日志「ddagrab 探测: 显卡0 "NVIDIA GeForce RTX 5070 Laptop GPU" #0=2560x1600 | 显卡1 "AMD Radeon(TM) 610M" #0=2560x1600」「ddagrab 采集已开始 2560x1600@60」「编码器 hevc_amf / 采集 ddagrab」「采集显卡: AMD Radeon(TM) 610M」「手机: first frame rendered」「停止: 帧 521，字节 6518497，dropped 0」；投屏前主界面显示「虚拟显示器 - · AMD Radeon(TM) 610M」，投屏中显示「`\\.\DISPLAY1` · AMD Radeon(TM) 610M」与「采集 61 fps / 发送 6.4 Mbps / 手机 60 fps / 上屏 21 ms」（截图 `quick17b/01_main_before.png`、`02_main_stream.png`；日志与设置 `quick17b/DroidExtend.log`、`settings.json`）。

### 3.5 Android 自动退出探针 T1

`probe_17b_autoexit.py`，exe `C89D4D64…` + APK vc84：开关开启（默认）+ 主机停止投屏 → 手机 Activity 退到后台耗时 **5.41 s / 5.43 s**（两次一致），logcat「auto  连接断开 5 秒，自动退出」；设置页复选框「断开连接或停止投屏后 5 秒自动退出」未勾选/勾选已实测（`probe/phone_settings.png`、`phone_settings_off.png`，横屏 3200x2136 下齿轮 `(3140,60)`、复选框 `(1062,1545)`）。T2/T3 期间用户正在使用手机，结果不作数（`autoexit/probe.log`）。

### 3.6 用户真机确认与最终构建

- 用户使用 `C89D4D64…` + vc84 真机测试三项 17b 修复，2026-12-22 01:50 确认「实测正常了 不要再测试了」（m78702）；随后用户 m78913 批准直接发版：「好 更新日志就像你和我说的这样写上去 你直接发版吧 其他的更新我i自己来」。
- 最终交付构建为 exe `219a782a…`、APK `d34c8763…`（vc84）、Setup `430cbc94…`：相对真机验证的 `C89D4D64…` + APK `e8254f4d…`，功能代码相同，差异为 17b 定稿文案（changelog/manual）、`APP_DATE="2026-12-22"`、两处等价写法（`is_none_or` → `map_or`、去掉多余借用）以及 MITNC-1.0 许可改动（LICENSE/关于/隐私/使用说明文案、`Terms.java` 条款）；最终三产物未再真机，许可改动后门禁于 03:11 复跑通过。

### 3.7 测试范围与未重跑项

- **未另派独立 verifier**：按用户要求停止测试并直接发版（m78671、m78702、m78913），本版没有独立 verifier 复核；本报告与证据归档如实记录，不声称独立复核。
- **17b 未重跑全量 e2e 与 `verify_330b`**：它们在 17b 前的 exe `fcdebe87…` + vc83 上通过；17b 仅做 `quick17b`、自动退出探针 T1 与用户本人真机实测。
- **40 分钟 GUI 稳定性未重跑**：按用户要求缩短测试，沿用阶段 13 的 1260 s / 2400 s（提前结束）记录，不做 PASS 声明。
- **最终 exe 未再真机**：见 §3.6；功能代码与 `C89D4D64…` 相同，APK vc84 未变。
- **最终许可构建未再真机**：见 §3.6；功能代码与 `C89D4D64…` 相同，APK 仅内嵌条款文案变化。
- **未验证项**：真实 UAC 自提权路径在 3.3.0 未改动（沿用 3.1.0/3.2.x 验证）；多指触摸、锁屏/来电中断、NVIDIA 控制面板（平台限制）等沿用既有边界。

## 4 已知限制与未验证

- **NVIDIA 控制面板**：平台限制，无法通过软件让 MttVDD 出现在 NVIDIA 控制面板；RTX HDR / G-SYNC 等面板功能仅对物理屏生效。
- **触摸边界**：触摸关闭期间点按不排队、重新开启后不补发；开启瞬间可能残留 1 次 stale Broken pipe（良性，不触发卡顿）。
- **稳定性未重跑**：见 §3.7。
- **许可**：MITNC-1.0 为源码可用许可（非 OSI 开源），Anthropic, PBC 及其关联方不在授权范围；第三方组件保留各自许可（见 `第三方组件许可.txt`）。
- **沿用既有边界**：更新包校验依赖 GitHub API 的 `sha256` 与发布正文校验表，尚无代码签名与安装回执；IE 代理不支持 PAC；测速依赖手机 `toybox nc` 且投屏中结果偏低；USB 驱动因授权不随包；安装/卸载虚拟显示驱动仍以隐藏 PowerShell 运行脚本；CLI 子命令日志仍为 UTC + `[INFO]`；`STAGE` 常量仍为 7；`--no-elevate` 模式下驱动开关不可用。

## 5 发布与归档

### 5.1 证据归档

`docs/evidence/stage17/` 的完整文件清单、文件数与字节数见 `EVIDENCE-INDEX.md`（归档生成时统计，含本报告副本与 `repo/` 快照）；布局如下；ZIP 还包含 `dist/notes-3.3.0.release.md` 与两份验收报告，并附 `EVIDENCE-INDEX.md`、`SUMMARY.md`、`INVENTORY.txt`、`MANIFEST.sha256`。

| 目录 | 内容 |
|---|---|
| `build/` | 构建日志（APK vc83/vc84、exe 三版、Setup 两版）、`bump.log`、`ARTIFACTS.txt` |
| `e2e/` | `e2e-final.log` 与 `real-full/` 全量 163/163 证据（summary.json + 6 组截图/日志） |
| `gates/` | `gates-final/`：summary、fmt、clippy、tests、verify-version、tests-en-stage7 |
| `verify/` | `verify_330b.py` 46/46：result.json、probe.log、A/B/C 日志、logcat、截图、settings |
| `quick17b/` | 17b AMD+AMF 实测：主界面截图 2 张、DroidExtend.log、settings.json |
| `autoexit/` | Android 自动退出探针：probe.log、DroidExtend.log、settings.json |
| `touch-ab/` | A/B 定位实验：probe.log、result.json、logcat.txt、DroidExtend.log、settings.json |
| `probe/` | 手机设置页截图（开关开/关、主页）与 ffmpeg ddagrab+AMF 参数实验日志 |
| `scripts/` | `verify_330.py`、`verify_330b.py`、`touch_ab.py`、`probe_17b_quick.py`、`probe_17b_autoexit.py`、`run_gates_final.py` |
| `repo/` | 冻结源文件快照：58 个修改文件 + `AGENTS.md`、`DroidExtend.ico`、`docs/ADR*.md`、`docs/STAGE17_ACCEPTANCE_REPORT*.md`、工作流与 `.gitignore` |
| `release/` | 发布记录（`release-record.md`）、`PRE-RELEASE-NOTE.md`、发布后 CI/Release API 记录（`github-*.json`、`ci-job-157054796257.log`） |

### 5.2 发布事实

- **发布**：3.3.0 正式版于 **2026-12-22 03:33:56 +08** 发布为 [v3.3.0](https://github.com/Blank2007/DroidExtend/releases/tag/v3.3.0)（release id `491732746`，`draft=false`、`prerelease=false`，`latest` 指向 `v3.3.0`；创建 03:33:48、发布 03:33:56 +08；正文 24,875 字符，自动追加「### 校验」表 6 行；校验表大小/SHA-256 与 6 资产 API digest 及本地文件逐一一致）。
- **发布提交与 tag**：`52325319ad674ecd4635203608d47ac98e0e8fdf`（短 `5232531`，父 `8a773182261933a38783e7a116496da9f4107eb9`，2026-12-22 03:33:36 +08，标题「DroidExtend 3.3.0 — 阶段 17：主界面实时指标与采集显卡切换、触摸关闭卡顿修复、Android 自动退出与 NVIDIA 控制面板说明」）；annotated tag `v3.3.0`（tag 对象 `8c0d1f7c60e4fab143b151f7095be7429bc480d8`，tagger `Void_Blank`）；远端 `rust-rewrite` = `5232531`。
- **6 个资产（全部 `uploaded`）**：`DroidExtend-Setup-3.3.0.exe` 28,378,688 B `430cbc94…`；`DroidExtend.apk` 162,083 B `d34c8763…`；`dx-app-3.3.0.exe` 5,668,352 B `219a782a…`；`Stage17-AcceptanceReport-zh.md` 29,194 B `eab22738…`；`Stage17-AcceptanceReport-en.md` 31,359 B `187590a6…`；`Stage17-Evidence-and-Release.zip` 18,468,196 B `b1468560…`（完整哈希见发布页校验表与 `docs/evidence/stage17/release/release-record.md`）。
- **CI**：发布提交的 `Rust CI` run [`50881730337`](https://github.com/Blank2007/DroidExtend/actions/runs/50881730337)（head `5232531`，03:33:48–03:37:33 +08）**completed success**，唯一 job `157054796257`「Rust baseline (fmt, clippy, test, xtask)」12 步全部 success（含 `xtask check` 的 `Result: PASS - 39 suites; 1492 passed; 0 failed; 4 ignored`），一次通过，无 fix-forward。
- **发布后回填**：回填提交 `624811edbf3394f53874b739870398805fd2afa0`（短 `624811e`，docs-only；父 `5232531`）仅改 docs 侧（本报告 §5.2/§5.1/DoD、开发日志 §83.3、CHANGELOG §83.3、`docs/evidence/stage17/release/` 发布记录与 API/CI 记录）；docs-only 未命中 `Rust CI` 的 `paths` 过滤，未触发新 CI run（最近一次仍为发布提交 run `50881730337` success）；`dist/` 发布快照、`notes-3.3.0.release.md`、`repo/` 源文件快照、`EVIDENCE-INDEX.md`/`SUMMARY.md`/`INVENTORY.txt`/`MANIFEST.sha256` 与 ZIP 均未改写。回填提交哈希见 `docs/evidence/stage17/release/release-record.md` §5。

### 5.3 升级与回滚

- **从 3.2.2 升级**：退出 DroidExtend，运行 `DroidExtend-Setup-3.3.0.exe`，或在程序内「检查更新」下载安装；设置、日志与用户数据保留，桌面快捷方式刷新。
- **从 3.0.2 / 3.1.0 升级**：必须手动安装一次 `DroidExtend-Setup-3.3.0.exe`（安装本身弹一次 UAC）；之后版本可程序内更新。
- **回滚**：退出后覆盖安装 `DroidExtend-Setup-3.2.2.exe`（或更早安装包）；旧安装包、分支与 tag 保留。
- **驱动与手机端**：虚拟显示器驱动沿用既有安装，无需重装；手机端可用本版 APK（vc84）或旧 APK。

---

*本报告由 AI 编码代理撰写。项目全部代码同样由它编写。*
