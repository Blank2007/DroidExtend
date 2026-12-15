# DroidExtend 阶段 2 验收报告（ADB 与 Android 设备管理）

> 日期：2026-12-16｜基线版本：`3.0.0-beta.2`（阶段 2 实现基线）；预发布备份：`v3.0.0-beta.3`（验收后已上传）｜分支：`rust-rewrite`（基线 `1587d02`；阶段 2 实现提交 `324bef9`）｜阶段 tag：`stage2-device`（已推送）｜状态：**阶段 2 已验收（2026-12-16）；预发布备份 [v3.0.0-beta.3](https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.3) 已上传；旧 2.4.9 仍为稳定发布版；不进入阶段 3**。
> 英文版：[STAGE2_ADB_ANDROID_DEVICE_MANAGEMENT.en.md](STAGE2_ADB_ANDROID_DEVICE_MANAGEMENT.en.md)。关联文档：[Rust 迁移深度审计报告](Rust迁移深度审计报告.md)、[ADR](ADR.md)、[协议冻结清单](协议冻结清单.md)、[功能兼容冻结矩阵](功能兼容冻结矩阵.md)、[阶段 1 验收报告](阶段1-工作区与应用骨架.md)、[阶段 2 验证员报告](evidence/stage2/verifier-report.md)。
> 证据：`docs/evidence/stage2/`；真实运行临时目录：`D:/probe_test/stage2_real/`（不进仓库）。阶段 2 主体只新增 Rust 代码、测试与文档/证据，未替换发布流程，未改 `host/` 旧实现；验收后的预发布备份见 §2.10。

## 1. 结论

### 1.1 总体判定

- **PASS（用户已验收，2026-12-16，m53737）**。审计 §9.1 阶段 2 范围全部落地：`dx-device` 实现 adb 子进程封装（超时/取消/kill/回收）、设备发现与精确 `--serial`、方向与物理尺寸解析、reverse 管理（只维护 27183/27184，绝不 `--remove-all`）、APK 版本读取（ZIP + 二进制 AXML + DEFLATE）与安装/重装/更新确认、HDC/USB 只读诊断（PowerShell 超时可回收），并新增 `dx-app device` 演示/验证入口；旧 `host/` 未改。
- **Rust 测试**：`cargo test --workspace --all-targets --offline` **586 passed / 0 failed / 0 ignored**（24 个测试套件）：`dx-core` 132 + 阶段 1 契约 48、`dx-device` 252 + 阶段 2 契约 74（独立验证员）、`dx-app` 43、`xtask` 16、7 个后续骨架 crate 各 3（21）。`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo run -p xtask --offline -- check`（24 suites / 586 passed）全部通过。
- **Python 测试**：`python -B -m unittest discover -s tests -t .` **237 tests OK**（原有 207 + 阶段 2 互操作 21 + 发布脚本测试 9；无 `dx-app.exe` 时互操作模块 skip）。阶段 1 互操作测试已改为从 `dx-app --version` 运行时读取版本/阶段，避免版本推进后误报。
- **独立验证**：`stage2-verifier`（task-21）结论 **PASS**，未发现实现缺陷；交付 74 个 Rust 契约测试、21 个 Python 对拍测试（约 20 组 AXML、11 组 devices、15 组 dumpsys/决策、9 组 getprop、15 组 screen）、假 adb fixture 与 [验证员报告](evidence/stage2/verifier-report.md)。OBS-01..10、GAP-1..5、UNVERIFIED 均记录在 §4。
- **真机结果**：小米平板 24091RPADC（`d1de99c4`，Android 17 / SDK 37）上完成只读矩阵、旧/新对拍 **9/9 逐项一致**、`prepare` 旧→新（2.4.9 vc65 → 3.0.0-beta.2 vc67）安装并启动、`--answer-update no/timeout` 立即返回且不安装、reverse 第三方隧道保留、`adb kill-server` / `adb usb` 重启恢复、端口占用诊断、`probe --serial` 固定不串台；测试后手机恢复为 2.4.9 vc65、reverse 27183/27184，无残留宿主机进程。
- **旧版未受影响**：安装版 `D:/DroidExtend/DroidExtend.exe` 哈希仍为 `69A1AF1C…49CF1`；阶段 2 实现未改 `host/`、`android/`、`tools/release.py`、`.github/workflows/ci.yml`（验收后仅 `tools/release.py` 增加 beta 三行警告强制，见 §2.11）；旧 2.4.9 安装未被阶段 2 脚本写入（`settings.json` 仅 `update_offered` 被外部更新为 `3.0.0-beta.2（测试版）`，见 §3.7）。
- **验收与云端备份**：用户 2026-12-16 验收并指示发布 prerelease、之后完成自动发布（m53737）；阶段 2 实现提交 `324bef9`、tag `stage2-device` 已推送；验收后 bump `3.0.0-beta.3` 并发布预发布备份 v3.0.0-beta.3（6 个资产，发布正文顶部按用户要求固定 3 行 `⚠️极度不建议更新该beta版`，§2.10）；`releases/latest` 仍为 v2.4.9。
- **自动发布**：按 m53737 新增 `tools/auto_release.py` 一键编排（提交/推送/tag/预发布/资产校验 + beta 三行警告强制），并补充测试；细节见 §2.11 与 `开发日志.md` §60。

### 1.2 审计 §9.1 阶段 2 范围与 DoD 对照

| 要求 | 交付 | 状态 | 证据 |
| --- | --- | --- | --- |
| adb 子进程（超时/取消/kill/回收），修复 M12，无残留 | `process.rs` 捕获文件 + 20 ms 轮询 + 16 MiB 截断 + 超时/取消 `taskkill /F /T` + `kill` + ≤2 s 有界回收 + Drop 清理；`transport.rs`/`adb.rs` | 完成 | §2.3；`dx-device` 单测、契约 ProcessTransport 9 项、真实 runner 测试 |
| 设备发现/选择与旧版同语义；`--serial` 不串台 | `devices.rs` 解析/选择/固定 serial；`probe`/`find_device` | 完成 | §2.4、§3.3、§3.4；11 组 oracle + 真机 |
| 方向/尺寸与旧版逐字一致 | `screen.rs`：`wm size` Physical→Override→裸尺寸；`cur=` 优先、`SurfaceOrientation` 回退 | 完成 | §2.4、§3.3；15 组 oracle + 真机 2136×3200 |
| reverse 只维护自有端口，不误清第三方 | `reverse.rs`：先删 27183/27184 再建，绝无 `--remove-all`；`remove_own_reverse` | 完成 | §2.4、§3.6；单测断言无 `--remove-all` + 真机 27299 保留 |
| APK 版本读取（含 DEFLATE）与安全上限 | `apk/`：ZIP 中央目录 + AXML + `miniz_oxide` inflate；上限/CRC/拒 zip64 | 完成 | §2.5、§3.3；dist APK 与约 20 组 AXML 对拍 |
| APK 安装/重装/更新确认/未知/缺 APK/失败提示 | `apk/mod.rs`：决策表、`UpdatePrompt`、`INSTALL_FAILED_UPDATE_INCOMPATIBLE` 卸载重试一次、`install_hint` | 完成 | §2.5、§3.4、§3.5；真机旧→新与 no/timeout |
| D12-01 只读诊断、单步失败不中断、PowerShell 超时可回收 | `diagnose.rs` + `powershell.rs`；行序/文案对旧逐字 | 完成 | §2.6、§3.3、§3.4；旧 diagnose 7 行逐字一致 |
| `dx-app device` CLI 可演示、退出码/JSON 稳定、不破坏阶段 1 | `dx-app/src/cli/device.rs` + `prepare.rs`；11 个子命令；0/1/2 退出码 | 完成 | §2.7；单测/互操作/真机 |
| 错误信息人话（冻结文案 zh/en） | `messages.rs`：`LocalizedMessage`、`DeviceFailure`、`DeviceEvent`、冻结 helper | 完成 | §2.2、§3.2；golden 测试与 oracle |
| 真机连接/断开/重连/APK 旧→新/不兼容/无残留/旧版对照 | 真机 R 矩阵（§3.4）；R-13 无样本标 UNVERIFIED | 完成（R-13 未验证） | §3.4、§4.3；证据目录 |
| 无 unsafe/未解释依赖；fmt/clippy/test 全过；文档中英成对 | 新增依赖仅 `miniz_oxide`（DEFLATE）；fmt/clippy/test/xtask 全过；报告/日志/README 中英 | 完成 | §3.8；`gates-2026-12-16.txt` |
| 回滚可行；旧 `host/` 与旧版不受影响 | 未改 `host/`；旧 Python 237 通过（含发布脚本 9）；旧 exe 哈希不变；手机恢复 2.4.9 | 完成 | §3.7、§5 |

### 1.3 交付物清单

| 类别 | 交付物 | 说明 |
| --- | --- | --- |
| 设备层 | `rust/dx-device/src/{lib,adb,locator,transport,process,devices,screen,reverse,prepare,messages,powershell,diagnose}.rs` | ADB 封装、设备/尺寸/reverse、prepare、诊断与冻结文案 |
| APK | `rust/dx-device/src/apk/{mod,zip,axml,inflate}.rs` | ZIP/AXML/DEFLATE 读取与安装/更新流程；含安全上限 |
| 演示入口 | `rust/dx-app/src/cli/device.rs`、`rust/dx-app/src/cli.rs`、`rust/dx-app/src/main.rs` | `dx-app device` 子命令；阶段 1 运行方式不变 |
| 阶段与依赖 | `rust/dx-core/src/{lib,error}.rs`、`rust/dx-device/Cargo.toml`、`rust/Cargo.lock`、`xtask`、`.github/workflows/rust.yml` | `STAGE=2`；`DxError` 新增 Adb/Timeout/Cancelled/Unsupported；新增 `miniz_oxide`；CI 沿用（未改） |
| 测试 | `rust/dx-device/tests/stage2_contract.rs`（74）、`tests/test_rust_device_interop.py`（21）、fixture、模块单测 252 | 验证员编写契约/对拍；模块单测由实现者编写 |
| 文档 | 本报告及英文镜像；`ADR.md`/`ADR.en.md` 阶段 2 实施记录；根 README、`rust/README.md`/`README.en.md`；`开发日志.md`/`CHANGELOG.en.md` §59、§60（预发布与自动发布） | 中英成对 |
| 证据 | `docs/evidence/stage2/` | 真机矩阵、旧版参考/对拍、门禁、验证员报告、环境与构建信息；发布后追加自动发布校验与 CI 证据 |

### 1.4 本阶段明确不包含

- `_keep_link` 自动重连、会话状态机、`StreamServer`、协议握手/上行、触摸监听/注入、虚拟屏/VDD、采集/编码、WebView2/UI、更新器、打包/签名/提权驱动安装、linkspeed 测速均不在阶段 2（阶段 3–9；D2-2）。
- 阶段 2 实现不修改 `host/` 旧 Python、`android/`、`tools/release.py`、`.github/workflows/ci.yml`、安装目录 `D:/DroidExtend`；不替换旧版入口。验收后为满足用户 m53737 的 beta 警告要求，仅 `tools/release.py` 增加警告强制与若干工具函数、新增 `tools/auto_release.py`（§2.11）。
- 不实现 300 s 更新询问/模态框（阶段 7）；`dx-device` 只提供纯逻辑 `UpdatePrompt` 与 `PromptOutcome`，CLI 用 `--answer-update` 模拟。
- 不自动卸载/覆盖用户其他 adb 隧道（只操作 27183/27184）；R-13 不同签名样本留阶段 8/发布测试。

## 2. 架构与实现

### 2.1 版本、阶段、依赖与工具链

- **版本/stage**：阶段 2 实现基线为 `3.0.0-beta.2`（D2-0：实现期不 bump）；用户验收后按 m53737 统一 bump `3.0.0-beta.3` 并发布预发布备份（§2.10）。`dx_core::STAGE = 2`、`STAGE_NAME = "device-management"`；验收后 `dx-app --version` 输出 `DroidExtend 3.0.0-beta.3 (stage 2: device-management)`；`xtask` 示例与骨架 crate 说明已同步到 stage 2。
- **依赖**：仅 `dx-device` 新增 `miniz_oxide = "0.8"`（`default-features = false`、`features = ["with-alloc"]`，锁定 0.8.9；传递 `adler2` 2.0.1）用于 APK manifest 的 DEFLATE 解压；ZIP/CRC32/AXML 自行实现；其余 crate 依赖不变（`dx-core` 仍只有 serde/serde_json；其他 9 个 member 零外部依赖）。未引入异步运行时或新线程库（ADR-001）。
- **工具链**：沿用 `rust/rust-toolchain.toml` 固定 `1.100.1`（minimal + rustfmt/clippy）、MSVC 2022、`Cargo.lock` 入库（现 4164 B）；本机 `cargo 1.100.1 (3acc79c0c 2026-11-05)`、`rustc 1.100.1 (20ddd0171 2026-11-25)`。
- **构建产物**：实现期 `cargo build -p dx-app --release --offline` → `rust/target/release/dx-app.exe` **1,099,776 B**、SHA256 `D21CABBBCDEF43E5F42F2BE00C10F42000F45B4DDBE356A8B565C4788D967305`（复制到 `D:/probe_test/stage2_real/dx-app.exe` 用于真机矩阵）；验收后 beta.3 重新构建的产物与哈希见 §2.10。

### 2.2 `dx-device` 模块

| 文件 | 职责 | 主要测试 |
| --- | --- | --- |
| `lib.rs` | 模块导出、端口/包名/超时/URL 常量 | 常量与导出 |
| `messages.rs` | `LocalizedMessage`（zh/en）、`DeviceFailure`、`DeviceEvent`、`EventSink`/`CollectingSink`、冻结文案与 `install_hint`/`huawei_hints`/`usb_mode_hint`/`hdc_conflict` | 契约文案 golden |
| `locator.rs` | `adb.exe` 定位（`tools/platform-tools` → PATH → `tools/sdk/platform-tools`）、APK 定位、默认临时目录 | 单测 |
| `transport.rs`/`process.rs`/`adb.rs` | 可注入 `AdbTransport`；真实子进程捕获文件/超时/取消/回收；`Adb` 命令表与 argv、`FakeTransport` | 34 项（含 ProcessTransport 真进程） |
| `devices.rs`/`screen.rs` | `adb devices -l` 解析、`probe_device`/`find_device`/`select_device`、`getprop`/手机信息、`wm size`/`dumpsys` 方向/尺寸解析、`describe_phone`/`huawei_hints` | 34 + 15 项 |
| `reverse.rs` | `ensure_reverse`（先删后建 27183/27184）、`remove_own_reverse`、`--list` 解析、事件 | 3 项 + 真机 |
| `apk/` | ZIP 中央目录/条目/CRC、AXML 字符串池与属性、inflate、`read_apk_version`、`decide_apk_action`、`prepare_apk`、`install_apk` | 252 中大部分 + 12 契约 + 21 对拍 |
| `powershell.rs`/`diagnose.rs` | PowerShell 探测与脚本执行（12 s/30 s、超时/取消回收）；只读诊断（adb 版本、设备、端口占用、HDC、PnP、USB 提示、华为提示） | 11 + 21 项 + 16 契约 |
| `prepare.rs` | `prepare_device`：reverse → APK 策略/安装 → 强制停止 → 300 ms → 启动；取消与事件 | 3 项契约 + 真机 |

### 2.3 ADB 子进程与传输

- **无 shell**：所有 adb 调用用 `OsString` 参数表直接 `CreateProcessW`（`CREATE_NO_WINDOW`、`stdin = null`），不经过 `cmd.exe`；`TMP`/`TEMP` 指向独立工作目录；stdout/stderr 合并捕获。
- **避免管道死锁（修 M12）**：输出写入唯一临时捕获文件（`dx-adb-{pid}-{id}-{nanos}.log`），每 20 ms 轮询；超过 16 MiB 截断并加 `[output truncated at 16 MiB]` 标记；非 UTF-8 用有损解码；不改写 ANSI。超时/取消时 `taskkill /F /T /PID` + `child.kill()` + ≤2 s 有界回收，`Drop` 兜底；成功/失败/超时均清理捕获文件。旧 `run` 超时后第二次 `communicate()` 无超时、旧 `_powershell` 超时不杀子进程的问题在本层消除。
- **返回语义**：非零退出码作为数据返回 `AdbOutput{code,text}`（由调用方判定），传输失败/超时/取消映射为 `DxError::Io/Timeout/Cancelled`；`Adb::run(serial, …)` 对空/空白 serial 拒绝；`run_raw` 不传 `-s`。默认超时 20 s；`devices`/`getprop` 25 s，`wm size`/`dumpsys` 20 s，`adb version` 10 s（失败回退 `?`，不失败）。
- **可测试性**：`AdbTransport` 注入 `FakeTransport` 覆盖全部命令与故障；真实 `ProcessTransport` 用系统 `cmd.exe` 与 `powershell` 测超时/取消/截断/无残留。

### 2.4 设备发现、方向/尺寸与 reverse

- **设备解析**：跳过 `List of devices attached`、daemon 启动/关闭 banner 与 `adb:` 闲聊行；解析 `serial state key:value …`，未知 state 归 `?`，重复字段后者覆盖；label 为 `<model|serial>  [state]  <serial>`（两空格）；检查 adb rc≠0 并给出 `adb failed (code N)` / `adb 没有应答`。旧版无条件跳首行且忽略 rc，daemon 启动时会把 `List of devices attached` 误当设备（OBS-01 修复）。
- **选择与固定 serial**：默认仍选首个 `state == "device"`（兼容旧语义）；`--serial` 走 pinned 精确匹配，缺失时返回“找不到序列号为 … 的设备（检查数据线和 USB 调试）”，**绝不回落到其他设备**；`probe --serial` 先固定查找再探测，实测 `deadbeef` rc1、`d1de99c4` rc0。
- **方向与尺寸**：`wm size` 依次取 `Physical size` → `Override size` → 裸尺寸；方向优先 `dumpsys window displays` 的 `cur=WxH`，不可用时回退 `dumpsys input` 的 `SurfaceOrientation` × 自然方向；异常返回 `None` 而不猜；`display_info` 与旧输出一致。
- **reverse**：`ensure_reverse` 对 27183（视频）与 27184（触摸）逐个先 `--remove` 自有端口、再 `reverse tcp:p tcp:p`；全程不调用 `--remove-all`（实现内断言）；`remove_own_reverse` 只删两条自有映射、成功不发事件；传输错误发事件并返回错误；直接 adb 反向不受影响。

### 2.5 APK 读取、决策与安装

- **读取**：自行解析 ZIP 中央目录/本地头（支持 STORED 与 DEFLATE），`miniz_oxide` 解压 `AndroidManifest.xml`，解析二进制 AXML 字符串池与 `versionCode`/`versionName`（UTF-8/UTF-16、typed/raw、越界/错误 dtype 安全处理）；任何异常/超限归未知，不 panic。
- **安全上限**：压缩条目 ≤4 MiB、解压 ≤8 MiB、条目 ≤4096、中央目录 ≤8 MiB、CRC 校验、拒绝 zip64/加密/多盘/数据描述符异常；非法输入统一未知。旧 Python 可接受 9 MiB 填充 manifest，Rust 拒绝（OBS-04，设计内差异）。
- **决策**：`decide_apk_action` 复刻旧表：无 APK → `NoApkFile`；未安装 → `InstallMissing`；`reinstall` → `Reinstall`；手机版本未知 → `UnknownVersion`；本地/手机 versionCode 比较 → `UpToDate` 或 `OlderOnPhone`（versionCode 优先，name 不同但 code 相同仍为最新；code 0 视为未知）。
- **安装**：`adb install -r`；遇 `INSTALL_FAILED_UPDATE_INCOMPATIBLE` 时 `uninstall` 后重试一次并置 `used_incompatible_fallback = true`（会清 App 数据，文档警告）；失败按冻结 `install_hint`（验证失败/用户限制/存储不足）或原始输出报告；`install_apk` 发 `InstallResult`/`InstallHint` 事件；`prepare_apk` 缺 APK 发 `ApkFileMissing`/`NoApkFile`。
- **更新询问**：`UpdatePrompt` + `PromptOutcome`（Yes/No/TimedOut/Unavailable）；`approve_on_timeout` 默认 false（与旧实际行为一致：超时不更新）；`OlderOnPhone` 仅在 Yes 时安装；旧 300 s 阻塞与模态框问题不带入 `dx-device`（CLI `--answer-update timeout` 立即返回；阶段 7 UI 实现询问）。

### 2.6 只读诊断与 PowerShell

- **PowerShell**：候选 `System32/WindowsPowerShell/v1.0/powershell.exe` → `powershell.exe` → `pwsh.exe` → `pwsh`；12 s 探测、脚本 30 s、16 MiB 截断、超时/取消 `taskkill` + `kill` + 有界回收、临时文件清理；无 PowerShell 时报告“不可用”而非误报。
- **诊断（D12-01）**：只读：adb 版本/可用性 → 设备列表 → `getprop`/手机描述 → 无设备时 raw/USB 模式提示 → PnP 异常设备 → HDC 进程与 8710 端口 → 27183/27184 占用者（`netstat` 解析 PID + 进程名）；单步失败继续；输出固定 7 行头尾（`—— 连接诊断 ——` … `—— 诊断结束 ——`，无前导空格），与旧 `core.py` 逐字一致；JSON 为 `{ok,lines:[{level,text}],rendered}`；缺 adb 时逐行给出说明；不杀进程、不装驱动、不 `kill-server`。
- **提示**：`huawei_hints`（5 行）、`usb_mode_hint`、`hdc_conflict`、`install_hint` 按旧文案逐字；中文默认；`--lang en` 切换冻结消息，但硬编码诊断行保持中文（D2-3/OBS）。

### 2.7 `dx-app device` CLI

- **入口**：`dx-app device <子命令> [flags]`；无 `device` 时保持阶段 1 的配置加载/迁移/日志行为。子命令：`adb-version`、`devices`、`probe`、`info`、`screen`、`reverse`（`--list`/`--remove-own`/默认 ensure）、`apk-version`、`apk-plan`、`apk-install`、`prepare`、`diagnose`、`help`。
- **共享参数**：`--adb`、`--root`、`--serial`、`--package`（默认 `com.droidextend`，非默认时 component 为 `{package}/.MainActivity`）、`--json`、`--lang zh|en`、`--help`；`prepare`：`--answer-update yes|no|timeout|unavailable`、`--approve-on-timeout`、`--no-launch`、`--no-reinstall`、`--apk`；`reverse`：`--list`/`--remove-own`。
- **退出码/通道**：0 成功、1 运行错误、2 用法错误；`--json` 时 stdout 只输出排序/2 空格/末尾换行的 JSON，人类错误到 stderr；成功人类输出到 stdout。诊断始终 rc0，行即使 Error 级也走 stdout。
- **`prepare` 默认**：`auto_launch = true`、`reinstall = true`（复刻旧 `install_apk` 动作；库 API 的 `PrepareOptions::default` 为 `reinstall = false`；CLI 用 `--no-reinstall` 关闭）；`--answer-update` 默认 `no`（旧“默认不更新”）；`prepare` 流程：ensure reverse → APK 策略/安装 → `am force-stop` → 300 ms（可取消）→ `am start`；启动失败只记录不使 prepare 失败。
- **安全边界**：`device` 路径不读写 `settings.json`/日志/数据目录；不改系统设置；不 `kill-server`；不 `--remove-all`；只操作选定 serial。

### 2.8 关键设计决策（D2-0..D2-6）

| 编号 | 决策 | 理由/影响 |
| --- | --- | --- |
| D2-0 | `STAGE=2`、`STAGE_NAME=device-management`；工作区/主机版本暂保持 `3.0.0-beta.2`，验收后预发布再 bump `3.0.0-beta.3` | 保持与已发布预发布一致；沿用阶段 1 流程 |
| D2-1 | APK DEFLATE 使用 `miniz_oxide` 0.8.9（`with-alloc`、无默认特性） | 避免自写 inflate 的正确性风险；依赖小、无 unsafe、无 C；仅 `dx-device` 使用；ZIP/CRC/AXML 仍自写以便审计 |
| D2-2 | linkspeed 不纳入阶段 2 | 需真实 27199 测速/会话配合；属后续阶段（3/7）；阶段 2 不新增网络监听 |
| D2-3 | 英文模式下诊断硬编码中文行保留 | 与旧版逐字兼容优先；统一本地化留阶段 7；报告记为 OBS |
| D2-4 | `prepare` 始终检查/安装 APK，忽略旧 `install_apk` 设置 | 旧 `prepare_device` 实际行为；保持兼容；设置键语义在阶段 7 重新评估 |
| D2-5 | R-12/R-13 缺不同签名样本时单测覆盖、真机标 UNVERIFIED | 不伪造证据；真实旧版 2.4.9（vc65）→ 新版升级已实测通过；不同签名留阶段 8/发布测试 |
| D2-6 | tag `stage2-device`；报告/证据位置与命名 | 与阶段 0/1 约定一致 |

### 2.9 相对旧 Python 的安全与鲁棒性修复

- reverse 不再 `remove-all`，只删/建 27183/27184；旧 `prepare_device` 会误删第三方 27299（真机 R-8 验证保留）。
- `devices` 正确跳过 daemon banner 并检查 adb rc；旧版会把 `List of devices attached` 当设备行、忽略 rc。
- 子进程超时/取消会真正杀进程树并有界回收、清理捕获文件；旧 adb 超时后二次 `communicate()` 无超时、PowerShell 超时不杀。
- APK 解析加大小/条目/CRC/zip64 上限，防 zip 炸弹与损坏输入；错误归未知，不 panic。
- 新增 `--serial` 精确固定，避免多设备串台；缺失 serial 明确报错不回落。
- 更新询问与阻塞分离：`PromptOutcome` 纯逻辑，CLI 立即返回；旧 UI 300 s 阻塞不带入设备层。
- 诊断只读且单步失败不中断，不杀 HDC、不装驱动、不 `kill-server`。

### 2.10 预发布备份 `3.0.0-beta.3`（2026-12-16）

- **触发**：用户验收阶段 2 后指示（m53737）：发布 prerelease 作为云端备份；之后完成自动发布；且每一版发布正文顶部必须先写三行完全相同的 `⚠️极度不建议更新该beta版`。
- **版本 bump**：`3.0.0-beta.2` → `3.0.0-beta.3`，同步 `host/version.py`（`APP_DATE=2026-12-16`）、`tools/installer/DroidExtend.iss`、`android/AndroidManifest.xml`（versionCode 67→68）、`rust/Cargo.toml`/`rust/Cargo.lock` 及 Rust/Python 测试中固定的当前版本。
- **行为**：与 2.4.9 运行时行为相同（仅版本标识变化）；不含阶段 3 代码，不替换旧版入口；`D:/DroidExtend` 安装未动。
- **构建（2026-12-16 01:33–01:34）与哈希**：

| 构件 | 大小 | SHA256 |
| --- | --- | --- |
| `dist/DroidExtend-Setup-3.0.0-beta.3.exe` | 41,523,762 B | `6C9C7F6844A36459F300F19628F940FCE5E92A632996033E61A0B202C60B466E` |
| `dist/DroidExtend.apk`（68 / 3.0.0-beta.3） | 153,891 B | `5D332F4572FE3A137DC28B3A97B0B3AC80BBB814E3D70EB1BD26B8ADCF39D5E7` |
| `DroidExtend.exe` | 6,256,705 B | `03F3CBBC4E69A9E76C3D8794AD9B15CB87693FAC9C543369838054968171D77F` |
| `dist/dx-app-3.0.0-beta.3.exe`（stage 2） | 1,099,776 B | `BB06BED9EAA3A32B5EF2FB6C2D6B007CF6FA051F422AEF355C8EAA0A00F92D2B` |

- **冒烟**：`D:/probe_test/v300b3` 独立副本（不得在仓库内直接运行 exe/安装器）提权启动，标题栏显示 `v3.0.0-beta.3`，日志首行为 `DroidExtend v3.0.0-beta.3 启动`，识别 `dist/DroidExtend.apk` 并提示已是最新版本；截图 `docs/evidence/stage2/release-3.0.0-beta.3-smoke.png`；随后退出，无残留进程。
- **预发布资产（6 个）**：Setup、`DroidExtend.apk`、`dx-app-3.0.0-beta.3.exe`、`Stage2-AcceptanceReport-zh.md`、`Stage2-AcceptanceReport-en.md`、`Stage2-Evidence-and-Rust-Device.zip`；发布页 `https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.3`，`prerelease=true`，正文顶部三行 beta 警告，末尾由 `tools/release.py` 自动追加校验表；`releases/latest` 仍为 v2.4.9。
- **标签**：`v3.0.0-beta.3` → 预发布提交；`stage2-device` → 阶段 2 实现提交 `324bef9`；`stage1-workspace-skeleton` → `d96fb39`；`stage0-baseline` → `73e6c41`（全部推送到 `rust-rewrite` / tags）。

### 2.11 自动发布：`tools/auto_release.py` 与 beta 三行警告强制

- **发布警告强制（`tools/release.py`）**：新增 `BETA_WARNING = "⚠️极度不建议更新该beta版"` 与 `BETA_WARNING_LINES = 3`；`is_beta_release`（`--prerelease` 或版本含 `beta`）为真时，`normalize_release_notes` 会剥离正文开头已有警告/空行后固定前置恰好 3 行，再去重/规范化；提交标题（`commit_subject_from_notes`）自动跳过警告行取首个标题；稳定版不前置。新增 `tests/test_release_notes.py`（9 tests）。
- **一键自动发布（`tools/auto_release.py`）**：只处理 beta；用法 `python tools/auto_release.py [版本|--next] --notes <合并中英 notes> [--asset ...]`。步骤：bump 版本（host/iss/Android/Rust 工作区与 Cargo.lock/Rust 与 Python 测试的当前版本号）→ 门禁（`cargo fmt --check`、`clippy -D warnings`、`cargo test --workspace --all-targets`、`xtask check`、release `dx-app` 构建）→ 构建 APK/exe/Setup → 用工作区外复制的 `dx-app.exe` 跑 Python 全套（含互操作）→ 调 `tools/release.py --prerelease`（唯一执行提交/推送/tag/发布/上传的入口）→ 通过 GitHub API 校验 prerelease 标志、正文前三行警告、6 个资产的大小与 SHA256 出现在校验表中、`releases/latest` 不是本 tag → 写 `dist/auto-release-<ver>.json`（可用 `--summary` 指定）。
- **目标/支持**：`--dry-run` 只列计划；`--no-build` 复用现有产物；`--skip-gates` 仅排障；稳定版仍直接走 `tools/release.py`。本次 beta.3 即由 `auto_release.py` 全流程执行（证据 `docs/evidence/stage2/auto-release-3.0.0-beta.3.json`）。
- **测试**：`tests/test_release_notes.py` 9 tests 覆盖三行常量、幂等/折叠/CRLF、稳定版不前置、提交标题跳过警告；`auto_release.py` 通过 `--dry-run` 与本次真实发布验证。`AGENTS.md` 已补充 beta 警告与自动发布说明。

## 3. 验证结果

### 3.1 Rust 自动测试

| 套件 | 数量 | 说明 |
| --- | --- | --- |
| `dx-core` 单元 | 132 | 阶段 1 配置/路径/日志/时间/版本/i18n/通知/错误（含阶段 2 错误变体） |
| `dx-core` `stage1_contract` | 48 | 阶段 1 契约回归 |
| `dx-device` 单元（lib） | 252 | messages、locator、transport/process/adb、devices/screen、apk（含 88 KB 对抗测试）、reverse、powershell、diagnose、prepare |
| `dx-device` `stage2_contract` | 74 | 验证员独立契约（见 §3.2） |
| `dx-app` 单元 | 43 | 阶段 1 CLI + `device` 解析/分派/错误码/JSON |
| `xtask` | 16 | 成员/版本/stage 校验与测试汇总 |
| 7 个骨架 crate | 21 | 各 3 |
| **合计** | **586** | 24 套件，`xtask check` PASS |

### 3.2 独立验证员结论（`stage2-verifier`，task-21）

- **结论：PASS**，未发现需要修复的实现缺陷；所有差异为设计内 OBS 或真机 UNVERIFIED。
- 交付：`rust/dx-device/tests/stage2_contract.rs`（74 tests，192,034 B）、`rust/dx-device/tests/fixtures/{fake_adb.cs,axml_*.hex,deflate_*.hex}`、`tests/test_rust_device_interop.py`（21 tests，53,235 B）、[验证员报告](evidence/stage2/verifier-report.md)。
- 覆盖：messages golden、devices/probe/select/getprop、screen、APK ZIP/AXML/决策/安装/`prepare_apk`、reverse（断言无 `--remove-all`）、prepare 事件顺序/取消/300 ms、diagnose 16 项、powershell 真 runner、ProcessTransport 9 项；Python 侧 21 项对拍旧 `apkver`/`adb`/`i18n` 与重建的 `session`/`core` 输出。
- 验证员未跑真机矩阵、R-13 样本与旧 Python 全量（由本报告 §3.4/§3.7 补齐）。

### 3.3 旧 Python 对拍（`rust-vs-old-compare.json`，9/9 MATCH）

| 检查 | 旧 Python | Rust | 结果 |
| --- | --- | --- | --- |
| adb 版本 | 1.0.41 | 1.0.41 | 一致 |
| 设备 label | `24091RPADC  [device]  d1de99c4` | 同左 | 一致 |
| physical_size | [2136, 3200] | [2136, 3200] | 一致 |
| screen_portrait | false | false | 一致 |
| describe_phone | `Xiaomi 24091RPADC · Android 17 (API 37)` | 同左 | 一致 |
| 本地 APK 版本 | (67, `3.0.0-beta.2`) | (67, `3.0.0-beta.2`) | 一致 |
| 起始 reverse 列表 | `UsbFfs tcp:27183 tcp:27183` + 27184 | 同左 | 一致 |
| diagnose 渲染 | 7 行（头尾无前导空格） | 逐字一致 | 一致 |
| 起始已装 APK | (65, `2.4.9`) | (65, `2.4.9`) | 一致 |

另：`apk-plan --no-reinstall` 起始判定 `older_on_phone`（手机 65/2.4.9，本地 67/3.0.0-beta.2）；`--lang en` 诊断仍为中文 7 行（D2-3）。

### 3.4 真机测试矩阵（R-1..R-17，`D:/probe_test/stage2_real/`）

环境：小米平板 24091RPADC（`d1de99c4`，Xiaomi，Android 17/SDK 37，面板 2136×3200），adb 1.0.41，Windows 11 10.0.26100 x64，`dx-app.exe` `D21CAB…7305`；测试时手机已装 2.4.9（vc65），仓库 APK 3.0.0-beta.2（vc67）。全部命令经提权服务（`admin_service` 127.0.0.1:47123）运行并记录。

| 编号 | 类型 | 实际操作 | 结果 | 证据 |
| --- | --- | --- | --- | --- |
| R-1 | 只读 | 无设备/断连：`adb -s d1de99c4 usb` 重启窗口内 `devices` n=0、`probe` rc1；未授权/离线/无设备文案由假 adb 单测与 oracle 覆盖；**未真实撤销 USB 调试授权/物理拔线** | PASS（部分） | `rust-r-extra-matrix.json`、`stage2_contract`、`test_rust_device_interop` |
| R-2 | 只读 | `adb-version`、`devices`、`probe`、`info`、`screen` | PASS | `rust-readonly-matrix.json`、§3.3 |
| R-3 | 只读 | `adb kill-server`（46 ms）；随后 `devices` 5.33 s 自动拉起 daemon，raw 含 banner 仍只解析出 1 台；`probe` 287 ms ready；`reverse` 405 ms all_ok | PASS | `rust-r-extra-matrix.json` |
| R-4 | 只读 | `--serial d1de99c4` 选中；`--serial deadbeef` rc1、文案人话、不回落；多设备解析/oracle 11 组；**真机未同时接第二台设备** | PASS（部分） | §3.6、`stage2_contract`、`test_rust_device_interop` |
| R-5 | 只读 | 未授权/离线状态文案与优先级由假 adb 单测/oracle 覆盖；**真机未撤销授权** | UNVERIFIED（真机） | `stage2_contract`、`test_rust_device_interop` |
| R-6 | 只读 | `screen`：Physical 2136×3200、portrait=false，与旧一致；未改分辨率/未旋转手机 | PASS（当前方向） | `rust-readonly-matrix.json`、§3.3 |
| R-7 | 只读 | 真实 adb 1.0.41 + JSON；缺失 adb 路径回退 `?` 与错误通道由单测/CLI 测试覆盖 | PASS | `rust-readonly-matrix.json`、`stage2_contract` |
| R-8 | 只读 | 先建第三方 `tcp:27299` → `reverse` ensure → list 同时含 27299/27183/27184；删除 27299 后仅剩自有两条 | PASS | `rust-r-extra-matrix.json` |
| R-9 | 只读 | 本地 dist APK (67, 3.0.0-beta.2)；缺失文件 rc1；未签名 (9, 1.5.1) 与损坏 ZIP 由 oracle/单测对拍 | PASS | `rust-readonly-matrix.json`、`rust-reverse-negative-matrix.json`、`test_rust_device_interop` |
| R-10 | 只读 | 起始 `older_on_phone`、升级后 `up_to_date`、缺 APK `no_apk_file`；未装/未知版本由 fake 单测覆盖 | PASS | `rust-prepare-matrix.json`、`stage2_contract` |
| R-11 | 写 | 经 `prepare` 从 65 安装 67：`Success`、后续 `apk-plan` 67 最新；未单独运行 `apk-install` 子命令 | PASS（经 prepare） | `rust-prepare-matrix.json` |
| R-12 | 写 | 旧 2.4.9（vc65）→ `3.0.0-beta.2`（vc67）：`yes` 安装并启动（2.25 s）；`no` 726 ms、`timeout` 767 ms 均立即返回、`update_declined`、手机仍 65；无 300 s 阻塞 | PASS | `rust-prepare-matrix.json`、`rust-r-extra-matrix.json` |
| R-13 | 写 | 不同签名/同包名 APK 样本：仓库无此样本；`INSTALL_FAILED_UPDATE_INCOMPATIBLE`→uninstall→重试一次的逻辑由 `stage2_contract` 覆盖 | UNVERIFIED（真机样本） | §4.3；`stage2_contract` |
| R-14 | 只读 | `diagnose` 7 行与旧逐字一致；占 0.0.0.0:27183 时第 5 行报 `被 python (pid …) 占用`，释放后恢复“空闲”；无设备/PnP/HDC 行由 fixture/单测覆盖 | PASS | `rust-readonly-matrix.json`、`rust-r-extra-matrix.json` |
| R-15 | 故障注入 | 真实 `cmd.exe` 与 PowerShell 超时/取消：进程树被杀、≤2 s 回收、捕获文件清理；未对真 adb 注入超时 | PASS（测试级） | `stage2_contract`、`verifier-report.md` |
| R-16 | 真机 | `adb -s d1de99c4 usb` 47 ms；2.5 s 后 devices n=0、probe rc1；随后 reverse 547 ms 恢复、dumpsys 可用；稍后 probe ready，transport_id 1→2；设备层不自动重试，会话重试留阶段 3 | PASS（设备级） | `rust-r-extra-matrix.json` |
| R-17 | 兼容/回滚 | Python 全量 237 OK（含发布脚本 9）；旧 exe 哈希不变；阶段 2 实现未改 `host/`/`android/`/发布流程（验收后仅按 m53737 增加 beta 警告/auto_release）；手机恢复 2.4.9 vc65 | PASS | §3.7、§6.3 |

### 3.5 `prepare` 全链路与手机恢复

- **旧→新（首次）**：手机 2.4.9 vc65；`prepare --no-reinstall --answer-update yes --json` rc0、2.25 s：reverse 27183/27184 均 `rc=0`；`older_on_phone` → 询问 Yes → `install` 67 `Success`；`force-stop` rc0；`am start` 输出 `Starting: Intent { cmp=com.droidextend/.MainActivity }`、`launched=true`；事件序列与旧文案一致（`apk_older` → `apk_installing` → `install_result` → `app_force_stop` → `app_launched`）。
- **再次 prepare（默认 reinstall=true）**：11.74 s rc0，重装 67 并启动；`apk-plan --no-reinstall` 判定 `up_to_date`（67/67）。
- **手机恢复**：`adb install -r -d` 拒绝降级（`INSTALL_FAILED_VERSION_DOWNGRADE`）；随后 `adb uninstall com.droidextend` 成功；安装安装版 2.4.9 APK 时 MIUI 弹出“USB 安装提示”确认框（`INSTALL_FAILED_USER_RESTRICTED`），在测试设备上点“继续安装”后 `Success`；最终 `dumpsys package` 为 vc65/2.4.9，reverse 27183/27184 恢复。**该卸载/重装会清空手机端 App 数据**，仅在测试设备执行并已恢复。

### 3.6 reverse 隔离、负向与故障注入

- **reverse 隔离**：第三方 27299 在 ensure 与 remove-own 全程保留；`reverse --remove-own` rc0、无事件、list 变空；随后 ensure 重建 27183/27184；`--list` 输出 `UsbFfs` 两行与旧一致。
- **固定 serial**：修复前 `probe --serial deadbeef` 会忽略 serial 返回 `d1de99c4`；修复后 rc1、`error=device operation failed`、`user_message=找不到序列号为 deadbeef 的设备（检查数据线和 USB 调试）`、`device=null`；`probe --serial d1de99c4` rc0 ready（新增单测 `probe_honors_pinned_serial_and_never_falls_back`）。
- **端口占用**：监听 `0.0.0.0:27183` 时诊断行 `端口 27183 被 python (pid 39720) 占用，投屏程序请先关掉。`，释放后回到“空闲”。
- **adb 服务/USB 重启**：见 R-3/R-16；daemon banner 不再被解析成设备；USB 重启后短暂离线由设备层如实报告，恢复后 reverse 可重建；重试循环留阶段 3。
- **负向 CLI**：`apk-version` 缺文件 rc1/JSON 错误/人话 stderr；`apk-plan` 缺 APK rc0 `no_apk_file`；未知子命令 rc2、JSON stdout、版本/帮助无副作用。

### 3.7 旧 2.4.9 与旧测试未受影响

- 安装版 `D:/DroidExtend/DroidExtend.exe` SHA256 `69A1AF1C…49CF1`（6256700 B）与阶段 0/1 相同；阶段 2 未启动/修改安装版 exe、未安装新版到 `D:/DroidExtend`。
- `D:/DroidExtend/settings.json`（1059 B，SHA256 `8181AA4F…7A7D`）：与阶段 1 备份相比仅 `update_offered` 由 `2.4.2-beta2（测试版）` 变为 `3.0.0-beta.2（测试版）`（2026-12-15 23:44:18 由外部更新提示写入，非阶段 2 脚本；未回滚）。
- `git diff 1587d02..324bef9` 不包含 `host/`、`android/`、`tools/release.py`、`.github/workflows/ci.yml`；验收后仅在 `tools/release.py` 追加 beta 警告强制、新增 `tools/auto_release.py` 与 `tests/test_release_notes.py`（§2.11），旧 `host/` 仍未改。Python 原有 207 测试 + 阶段 2 互操作 21 + 发布脚本测试 9 = **237 tests OK**；阶段 1 互操作断言改为运行时读取版本/阶段，未放宽容错语义。
- 手机测试后恢复 2.4.9 vc65、reverse 27183/27184；无宿主机 `DroidExtend` 进程残留；测试创建的 27299 已删除。

### 3.8 门禁汇总（2026-12-16）

| 门禁 | 结果 | 证据 |
| --- | --- | --- |
| `cargo fmt --all -- --check` | rc0 | `gates-2026-12-16.txt` |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | rc0 | 同上 |
| `cargo test --workspace --all-targets --offline` | 24 套件，586 passed / 0 failed | 同上；`stage2_contract` 74、单测 252 等 |
| `cargo run -p xtask --offline -- check` | PASS，24 suites / 586 passed | 同上 |
| `python -B -m py_compile …` | rc0 | `gates-python-2026-12-16.txt` |
| `python -B -m unittest discover -s tests -t .`（`DX_APP_EXE=…/dx-app.exe`） | 237 tests OK（80.7 s） | 同上 |
| 文档门禁 | docs 20 文件 0 issue；仓内文档 116 文件 0 issue | 见 §6.2；`doc_check_docs.py`/`tools/tmp/doc_tidy_test.py` |
| 预发布构建/冒烟 | beta.3 独立副本 `v300b3` 启动冒烟（标题栏/日志/APK/最新版本）通过 | §2.10；`release-3.0.0-beta.3-smoke.png` |
| 远端 CI | 预发布提交推送后运行（结果见 §7 与 `docs/evidence/stage2/github-actions-*.json`） | GitHub Actions `Rust CI` |

### 3.9 环境与工具层说明（非产品缺陷）

- 本会话在 DSH 沙箱中，位于工作区内的 exe 写工作区外报 `os error 5`：Rust 测试把 `TEMP`/`TMP` 指到 `rust/target/test-tmp`；真机矩阵把 `dx-app.exe` 复制到 `D:/probe_test/stage2_real/` 运行。
- adb 与 PowerShell 需经提权服务（127.0.0.1:47123）启动；普通权限 adb 会因 daemon/TEMP 权限失败。真机矩阵全部经该服务执行。
- 提权 Python 用 `subprocess.run(capture_output=True)` 首次拉起 adb daemon 时，daemon 继承管道导致 `communicate()` 不返回（测试编排问题，不是 dx-app 缺陷）；改用文件重定向 + `Popen.wait(timeout)` 后正常。已启动 daemon 后普通权限 adb 不可用，统一走提权服务。
- 真机矩阵耗时（单次，含 adb 启动/系统调用）：`devices` 254 ms、`probe` 304 ms、`info` 367 ms、`screen` 643 ms、`reverse --list` 342 ms、`reverse --remove-own` 334 ms、`reverse ensure` 491 ms、`prepare` 2.25 s（安装）/11.74 s（重装）、`prepare no` 726 ms、`prepare timeout` 767 ms；未做系统级性能/资源对比（设备层 adb 调用为主，非阶段 2 目标）。


## 4. 偏差、观察项与未验证项

### 4.1 OBS（观察项，均非阻塞）

| 编号 | 内容 | 影响/处理 |
| --- | --- | --- |
| OBS-01 | `devices` 解析修复：跳过 daemon banner/`List of devices attached`/`adb:` 闲聊行；检查 adb rc≠0；`raw` 保留原始行未 trim；`model:` 为空时 label 回退 serial（旧版返回空名） | 正常输出与旧一致；banner/rc 场景为有意修复（旧会把表头当设备、忽略 rc）；已用 11 组 oracle 对拍 |
| OBS-02 | pinned `--serial` 新语义：失败 rc1、`device operation failed`、文案“找不到序列号为 NOPE 的设备（检查数据线和 USB 调试）” | 旧版无固定 serial 能力；pinned 不回落已真机/单测验证（§3.6） |
| OBS-03 | 缺 APK 时 `apk-plan` 仍先查询手机（`pm path`）再返回 `no_apk_file`；`versionCode > u32::MAX` 归未知 | 决策结果一致，仅调用序列/极端值不同；不影响真机与旧 2.4.9 |
| OBS-04 | APK 安全上限：单条目解压 8 MiB、压缩 4 MiB、中央目录 8 MiB、条目 4096；旧版可接受 9 MiB 填充 manifest，Rust 拒绝并归 unknown | 设计内安全差异；文档已在 §2.5 注明；真实 APK 仅 ~154 KB |
| OBS-05 | `DeviceEvent::render(lang)` 返回含 zh/en 的 `LocalizedMessage`、不按 lang 过滤，由调用方取字 | API 签名易误解；输出文案全部正确；阶段 7 UI 消费事件时按 lang 取字 |
| OBS-06 | 诊断头尾无前导空格：`—— 连接诊断 ——` … `—— 诊断结束 ——`；始终 rc0，行即使 Error 级也走 stdout | 与旧 `core.py` 实际输出逐字一致（research 草稿缩进未采纳） |
| OBS-07 | 隔离 `USERPROFILE/LOCALAPPDATA` 下运行任意 `dx-app` 命令时，Windows 自动创建空 `profile/AppData` 等目录；`DROIDEXTEND_HOME` 为空，不写 settings/log/data | 操作系统行为；`device` 路径本身不写数据目录 |
| OBS-08 | ProcessTransport：捕获文件成功/失败/超时/取消后均删除；>16 MiB 追加截断标记；超时/取消 `taskkill /F /T` + `kill` + ≤2 s 回收；TMP 不可写回退系统 temp | 已由 9 项真实进程测试覆盖；M12 修复 |
| OBS-09 | CLI 退出码/通道：用法错误 rc2（人类 stderr/JSON stdout 空 stderr）；运行期 rc1；JSON 人类消息与诊断分流；`apk-version` 缺失时 JSON 仍向 stderr 打印 `APK file not found`；人类成功输出 `<path>: <versionName> (versionCode N)` | 与契约一致；验证员与 CLI 单测覆盖 |
| OBS-10 | 真实 PowerShell runner 测试用互斥锁串行化（共用 pid 前缀临时文件） | 仅测试竞态，不影响实现 |

### 4.2 GAP（继承自阶段 2 调研，非本阶段范围）

- **GAP-1**：未接入会话/投屏/触摸帧；设备级验证 ≠ 端到端重连（阶段 3/7）。
- **GAP-2**：无 UI 更新询问框；CLI 用 `--answer-update` 模拟，300 s/模态框问题留阶段 7。
- **GAP-3**：驱动安装、设备管理器、提权操作不在阶段 2，仅提供只读诊断信息/常量。
- **GAP-4**：linkspeed/端口自动限速未实现（D2-2）。
- **GAP-5**：Python 互操作未重复覆盖 reverse/`prepare`/`apk-install` 的 CLI argv 序列、diagnose CLI 行序与 ProcessTransport 超时/取消/残留；由 Rust `stage2_contract` 的 fake/真实进程测试覆盖。

### 4.3 UNVERIFIED（未伪造，留待后续）

| 项 | 说明 | 计划 |
| --- | --- | --- |
| R-1 真机无设备/拔线/未授权 | 只实测了 `adb usb` 重启窗口内 `devices` n=0/probe rc1；未真实撤销 USB 调试授权、未物理拔线；未授权/离线文案由假 adb/对拍覆盖 | 阶段 3 会话重连测试时补 |
| R-4 多设备 | 单设备真机；多设备解析与 pinned 不回落由 11 组 oracle/契约测试覆盖；未同时接第二台真机 | 有多设备时补 |
| R-5 未授权/离线真机 | 仅假 adb/oracle；真机未撤销授权 | 阶段 3/验收补 |
| R-13 不同签名 APK | 仓库无已签名旧版/异构签名样本；`UPDATE_INCOMPATIBLE`→uninstall→重试逻辑由 `stage2_contract` 覆盖 | 阶段 8/发布签名测试准备样本 |
| R-15 真 adb 超时注入 | 超时/取消/回收由真实 `cmd.exe`/PowerShell 与测试级覆盖；未对真 adb 注入超时 | 可接受；ProcessTransport 通用 |
| PowerShell 5.1 中文代码页 | 本机 PowerShell 真实 runner 通过；未在其他目标机中文代码页验证 | 阶段 3/7 现场补 |
| 远端 CI | 阶段 2 未 push，未触发 GitHub Actions；本地固定 1.100.1 全绿；阶段 1 提交的 CI 已 success | 验收后推送验证 |

### 4.4 旧版维护清单的处理

- 审计 §8.2 第 6 项要求“把 §6 中必须立即修的项列为旧版维护清单或 Rust 阶段验收项”；阶段 0 已由用户确认按“Rust 阶段验收项 + 旧 Python 不修（除非阻塞）”处理。
- 阶段 2 涉及旧版缺陷均只在 Rust 侧修复/验收：M12 adb 子进程超时/回收（`process.rs`）、reverse 误删第三方（`reverse.rs`）、daemon banner/rc（`devices.rs`）、APK 解析上限（`apk/`）、PowerShell 超时（`powershell.rs`）。旧 Python 保持 2.4.9 行为不变。
- 仍待阶段 7/9–10 处理的旧版项（关闭询问/主题持久化、更新询问阻塞、UI 迁移提示、打包/卸载、签名等）继续保留在功能兼容矩阵与 ADR 对应条目，不在阶段 2 偷改。

## 5. 回滚与下一步

### 5.1 回滚

- 阶段 2 实现（`324bef9`、tag `stage2-device`）只新增 Rust 代码、测试与文档/证据，未改 `host/`、未替换旧版入口。β 预发布 `v3.0.0-beta.3` 为云端备份（行为等同 2.4.9，仅版本标识）；回滚 = 删除 GitHub 预发布 `v3.0.0-beta.3` 与远端 tag（或将 `rust-rewrite` 回退到 `stage1` 提交 `1587d02`/阶段 2 提交 `324bef9`）；旧 2.4.9 安装与 `v3.0.0-beta.2` 不受影响。
- 真机侧：测试后已恢复 2.4.9 vc65、reverse 27183/27184；如回滚阶段 2，无需改手机。旧 `D:/DroidExtend` 未动（exe 哈希不变）。
- 若 `dx-app device` 出现不可预期写操作：其代码路径不写 settings/log/data、不 `kill-server`、不 `--remove-all`、不装驱动；可停用该子命令回到阶段 1 用法。
- 自动发布脚本只编排既有构建/门禁/`release.py`；回滚它不影响旧版发布；稳定版仍走 `tools/release.py`（不带 `--prerelease`，不加 beta 警告）。

### 5.2 下一步

1. 阶段 2 已由用户验收（m53737）；按指示完成 `3.0.0-beta.3` 预发布、6 资产上传、本地/远端 tag 与 `stage2-device` 推送，以及自动发布脚本与 beta 三行警告强制（§2.10/§2.11）。
2. 后续每阶段验收后：以 `tools/auto_release.py --next`（或指定 beta 版本）一键完成 bump、门禁、构建、发布与校验；稳定版仍直接走 `tools/release.py`。
3. 启动阶段 3（按审计 §9.1 顺序；待用户指示）；阶段 2 建立的 `Adb`/`devices`/`reverse`/`apk`/`diagnose` API 与 CLI 作为后续会话/连接层基座，设备重试/会话状态机在阶段 3 接入。

## 6. 证据与复现

### 6.1 证据索引（`docs/evidence/stage2/`）

| 文件 | 内容 |
| --- | --- |
| `verifier-report.md` | 独立验证员报告（PASS；74 Rust + 21 Python 详表、OBS/GAP/UNVERIFIED） |
| `real-environment.json` | 环境快照：dx-app/APK/旧安装哈希、设备、手机终态 |
| `build-info.json` | 工具链、依赖、Cargo.lock、各产物/旧安装/手机状态 |
| `gates-2026-12-16.txt` | Rust fmt/clippy/test/xtask 输出 |
| `gates-python-2026-12-16.txt` | Python py_compile + 237 tests（含发布脚本 9）输出 |
| `dx-app-version.txt` / `dx-app-device-help.txt` | `--version` 与 `device --help` 原文 |
| `old-python-reference.json` / `old-python-diagnose.json` | 旧 Python 对拍基线（设备/尺寸/信息/诊断/APK/手机安装态） |
| `rust-readonly-matrix.json` | 真机只读矩阵（11 子命令、耗时、JSON） |
| `rust-prepare-matrix.json` | 真机 `prepare`（yes/默认重装/plan） |
| `rust-reverse-negative-matrix.json` | reverse 隔离/remove-own/负向 CLI（pinned、缺 APK、缺参） |
| `rust-r-extra-matrix.json` | R-3 adb 重启、R-8 第三方 27299、R-12 no/timeout、R-14 端口占用、R-16 adb usb、probe 修复 |
| `rust-vs-old-compare.json` | 9/9 旧新对拍 |
| `release-3.0.0-beta.3-smoke.png` | beta.3 独立副本启动冒烟截图（标题栏/日志/APK/最新版本） |
| `auto-release-3.0.0-beta.3.json` | `tools/auto_release.py` 发布后校验摘要（6 资产大小/SHA256、三行警告、latest） |
| `github-actions-rust-ci-*.json` | 预发布提交的远端 `Rust CI` 运行结果（发布后记录） |

### 6.2 复现命令

```powershell
#1) Rust 全量门禁（cargo 在 C:/Users/15530/.cargo/bin，TEMP 指到仓内）
$env:PATH = "C:/Users/15530/.cargo/bin;" + $env:PATH
$env:TEMP = "D:/dsh projects/droid-extend/rust/target/test-tmp"
$env:TMP = $env:TEMP
cd "D:/dsh projects/droid-extend/rust"
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo test --workspace --all-targets --offline
cargo run -p xtask --offline -- check
cargo build -p dx-app --release --offline
```

```powershell
#2) Python 全量（含阶段 1/2 互操作；可把 release 二进制复制到工作区外再传路径）
cd "D:/dsh projects/droid-extend"
$env:DX_APP_EXE = "D:/probe_test/stage2_real/dx-app.exe"
C:/Python314/python.exe -B -m unittest discover -s tests -t .
```

```powershell
#3) 真机矩阵（需提权服务 127.0.0.1:47123；脚本在 D:/probe_test/stage2_real/）
#run_readonly_matrix.py / run_prepare_matrix.py / run_reverse_negative.py / run_r_final.py / compare_stage2.py
```

- 真机矩阵脚本经 `admin_service` 以提权身份执行 `D:/probe_test/stage2_real/dx-app.exe`（SHA256 `D21CAB…7305`）；输出 UTF-8 JSON 落 `D:/probe_test/stage2_real/` 后复制到本目录。预发布 beta.3 的 `dx-app` 为 `BB06BE…92D2B`（§2.10）。
- 自动发布复现：`C:/Python314/python.exe -B tools/auto_release.py --next --notes dist/notes-<ver>.release.md --asset dist/Stage2-AcceptanceReport-zh.md --asset dist/Stage2-AcceptanceReport-en.md --asset dist/Stage2-Evidence-and-Rust-Device.zip`（需 `GIT_EXE` 与 token；上传直连失败时设 `DX_UPLOAD_PROXY=http://127.0.0.1:7897`）。
- 测试手机为 `d1de99c4`（24091RPADC）；测试中使用真机已装旧的 2.4.9，随后安装仓库 `dist/DroidExtend.apk`（67/3.0.0-beta.2）；结束时已恢复 2.4.9 vc65、reverse 27183/27184。
- 注：测试脚本与临时运行目录在仓库外，不进 git；证据 JSON/文本在仓库内，可审计。

### 6.3 旧版与仓库完整性

- `D:/DroidExtend/DroidExtend.exe`：6256700 B，SHA256 `69A1AF1C6EF1017ED4A6EB1321E4376D4A66D79FC4E008044CA5D5A809549CF1`（未变）。
- `D:/DroidExtend/dist/DroidExtend.apk`：`57D56F77…05A2`（65/2.4.9，未变）；仓库 `dist/DroidExtend.apk`：`5D332F45…D5E7`（68/3.0.0-beta.3；阶段 2 实现基线为 67/3.0.0-beta.2，`D56E2C4B…750F`）。
- `D:/DroidExtend/settings.json`：1059 B，`8181AA4F…7A7D`；与阶段 1 备份仅 `update_offered` 差异（外部更新提示写入，非阶段 2 脚本）。
- 阶段 2 实现（`324bef9`）未改 `host/`、`android/`、`.github/workflows/ci.yml`；验收后仅 `tools/release.py` 加 beta 警告强制并新增 `tools/auto_release.py`/`tests/test_release_notes.py`；`git diff 1587d02..324bef9` 可核对实现范围。

## 7. ADR / 审计映射

| 文档 | 阶段 2 对应 |
| --- | --- |
| ADR-001（无异步运行时/最小依赖） | `dx-device` 只用同步线程 + 子进程；新增 `miniz_oxide`（无默认特性、`with-alloc`、无 unsafe），理由 D2-1；阶段 2 实施记录已追加 |
| ADR-005（配置 schema v1/迁移/损坏隔离） | 阶段 2 不改配置层；`device` 路径不读写 settings/log/data；旧数据迁移由阶段 1 提供 |
| ADR-010（标题栏） | 阶段 2 不涉及 UI；阶段 7 处理 |
| ADR-012（工具链/CI 基线） | 沿用固定 1.100.1 + `rust-toolchain.toml` + `Cargo.lock`；阶段 2 实施记录已追加；预发布推送后由 GitHub Actions `Rust CI` 实际执行（证据 `docs/evidence/stage2/github-actions-rust-ci-*.json`） |
| 用户 m53737 / 自动发布 | beta 三行警告强制（`tools/release.py` + `tests/test_release_notes.py`）、`tools/auto_release.py` 一键预发布与 API 校验；见 §2.10/§2.11 |
| 审计 §9.1 阶段 2 | 范围/DoD 对照见 §1.2；R 矩阵见 §3.4；OBS/GAP/UNVERIFIED 见 §4；旧版/new 差异见 §2.9 |
| 审计 §8.2 旧版维护项 | 见 §4.4；阶段 2 修复均为 Rust 侧验收项，旧 Python 不动 |
| 协议冻结清单 / 功能兼容冻结矩阵 | 阶段 2 未改协议/配置/UI 文案；`adb`/`apk`/`reverse`/`diagnose` 行为对照见 §2/§3 |

## 8. 验收结论与待确认

### 8.1 结论

- **阶段 2 PASS（用户已验收，2026-12-16，m53737）**：范围/DoD 全部落地，Rust 586 / Python 237 全绿，独立验证 PASS，真机只读/旧新对拍 9/9/`prepare` 旧→新/恢复与故障矩阵通过；未发现阻塞缺陷。
- **预发布与自动发布已完成**：按 m53737 发布 `v3.0.0-beta.3`（6 资产、正文顶部三行 `⚠️极度不建议更新该beta版`、`prerelease=true`、`latest` 仍 v2.4.9）；`tools/auto_release.py` 一键编排已落地并在 beta.3 上实测（§2.10/§2.11）。
- 残余风险：R-13 不同签名样本、R-1/R-5 真机未授权/拔线、多设备、PowerShell 其他机代码页留后续阶段（§4.3）；设计内差异 OBS-01..10 已记录。
- 旧 2.4.9 安装未动（exe/settings/APK 哈希见 §6.3）；阶段 2 实现提交 `324bef9`、tag `stage2-device` 已推送；`stage1` 预发布 `v3.0.0-beta.2` 保持可用。

### 8.2 用户已确认与后续安排

1. 阶段 2 验收通过；按 m53737 完成 `3.0.0-beta.3` 预发布、push `rust-rewrite` 与 tags、上传报告/证据/dx-app、触发远端 CI；后续每阶段验收后使用 `auto_release.py` 自动发布 beta 备份。
2. 接受 §4 设计内差异（reverse 只维护自有端口、devices banner/rc 修复、APK 8 MiB 上限、`--serial` 固定、诊断中文行 D2-3、`prepare` 默认重装）；OBS-01..10 记录在案。
3. R-13 不同签名样本留阶段 8/发布测试前补齐；R-1/R-5 真机未授权/拔线留阶段 3 会话层一起做。
4. 旧版维护清单继续按“不修旧 Python、由 Rust 各阶段验收项覆盖”执行。
5. 下一阶段（阶段 3）待用户指示启动；不提前进入。
