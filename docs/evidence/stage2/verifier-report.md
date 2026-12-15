# 阶段 2 独立验证报告（stage2-verifier / task-21）

- 日期：2026-12-16（Asia/Shanghai）
- 仓库：`D:/dsh projects/droid-extend`，分支 `rust-rewrite`
- 角色：独立验证者（不修改实现文件；仅拥有 `rust/dx-device/tests/**`、`tests/test_rust_device_interop.py`、`docs/evidence/stage2/verifier-report.md`）
- 结论：**PASS（独立验证通过）** — 契约 API、冻结文案、假 adb 集成流、旧 Python 对拍、CLI 退出码/JSON/help、ProcessTransport 超时/取消/无残留全部通过；未发现实现缺陷，所有暴露出的差异均为设计内 OBS（见 §4）或真机 UNVERIFIED（见 §4.3）。

## 1. 交付物与执行命令/结果

| 交付物 | 内容 |
|---|---|
| `rust/dx-device/tests/stage2_contract.rs`（192,034 字节，74 个测试） | 独立契约测试：messages/devices/probe/screen/apk/reverse/prepare/diagnose/powershell/process 全模块 |
| `rust/dx-device/tests/fixtures/fake_adb.cs` | C#5 假 adb fixture（`#MATCH` glob、`#OUT/#ERR/#CODE/#SLEEP/#SPAWN/#FILL/#BYTES`，记录 calls；Rust 测试与 Python 互操作测试共用） |
| `tests/test_rust_device_interop.py`（53,235 字节，21 个测试） | 调 `dx-app.exe` 与旧 Python（`host/apkver.py`、`host/adb.py`、`host/i18n.py`）对拍；无二进制时 skip |
| `docs/evidence/stage2/verifier-report.md` | 本报告 |

执行结果（均在当前工作树；Rust 运行环境 `$env:TEMP=$env:TMP='D:/dsh projects/droid-extend/rust/target/test-tmp'`）：

| 命令 | 结果 |
|---|---|
| `cargo test -p dx-device --test stage2_contract` | **74 passed; 0 failed; 0 ignored**（1.55s） |
| `cargo fmt --all -- --check` | **exit 0**（无差异） |
| `cargo clippy -p dx-device -p dx-app --all-targets -- -D warnings` | **exit 0**（0 warnings） |
| `python -B -m unittest tests.test_rust_device_interop`（`DX_APP_EXE=D:/probe_test/dx-app-verifier.exe`） | **Ran 21 tests in 68.9s — OK** |

说明：`D:/probe_test/dx-app-verifier.exe` 是 `rust/target/release/dx-app.exe` 的副本（mtime 2026-12-16 00:06:44），晚于 `dx-device`/`dx-app` 全部源文件最新修改（00:06:30），即对拍针对当前实现。互操作测试二进制解析顺序：`DX_APP_EXE` → `DX_APP_BIN` → `rust/target/release/dx-app.exe` → `rust/target/debug/dx-app.exe`，均不存在则整模块 skip。旧 `host/session.py` 依赖 GUI 栈不可直接 import，其 probe/find 文案按 `host/session.py:789-829` + `host/i18n.py` 重建为 oracle；诊断行序按 `host/webui/core.py:566-609` 逐字快照。

## 2. 覆盖矩阵（research §4.1/§4.2）

### 2.1 Rust `stage2_contract.rs`（74）

- messages/文案 golden（10）：冻结失败文案 zh/en；APK/reverse 冻结文案；`Language::Auto→zh` 与 `LocalizedMessage::plain`；`DeviceFailure` text/diagnostic 分离；`install_hint` 优先级/大小写；`huawei_hints` 与 devices 常量一致；`usb_mode_hint`/`hdc_conflict` 对照旧 `adb.py`；`DeviceEvent::render` 冻结 wording；`CollectingSink` 保序/可取走。
- devices/probe/select/getprop（11）：`parse_devices` banner/chatter/字段/不误把无冒号 token 当字段；13 种已知 state 与裸 CR；`probe_device` 四态与失败/取消；`select_device` 旧规则与 pinned；`find_device`/`find_device_pinned`；`getprop` 正则子集；`is_huawei` 仅 vendor 字段；`describe_phone`；argv 表。
- screen（7）：`parse_physical_size` 优先级、`cur=` 解析、SurfaceOrientation、`screen_portrait_from` 全组合、两条 grep 命令字符串与 20s 超时、回退链、降级 None 但取消传播。
- apk（12）：独立构造 ZIP/AXML 样本；对抗属性（重复/错误 dtype/raw vs typed/越界/非 UTF8）；ZIP 对抗（压缩/解压超限、坏 CRC、截断、缺失 manifest、STORED、zip64、加密、方法 9）；`parse_installed_version`；`install_hint`；`decide_apk_action` 全表；`prepare_apk` 各分支（缺 APK、未安装、reinstall、unknown、up_to_date、older 的 prompt 各回答）；`install_apk` 的 UPDATE_INCOMPATIBLE 回退与失败报告；低层 `Adb::install/uninstall/查询`；查询失败与默认 APK 查找。
- reverse（3）：默认映射先 remove 后 add 且顺序 host→touch；失败继续与自定义映射；传输错误/取消/空 serial/`remove_own_reverse`；**显式断言全程不出现 `--remove-all`**（`reverse.rs:224-225` 也在实现内断言）。
- prepare（3）：全链 9 次调用顺序与事件序列；约 300ms 启动延迟（实测 ≥280ms）与延迟中取消/`auto_launch=false`；失败/取消/参数校验/launch rc≠0 只记录不失败。
- diagnose（16）：端口/HDC/PnP 解析表；脚本常量；三态端口行；报告渲染与 JSON；缺 adb 逐行行序快照（含 problems/HDC/占用）；仅 holder；开始前取消；脚本中取消/runner 取消返回部分报告；fake adb + ProcessTransport 全链；空设备 raw+PNP+占用；fake adb 失败报 `adb 不可用`；version 阶段取消。
- powershell（3）：常量与 FakeScriptRunner；真实 PS 探测+脚本；真实超时/取消 kill 子进程（真实 runner 测试用 `POWERSHELL_TEMP_LOCK` 串行化，避免同 pid 前缀临时文件互见）。
- ProcessTransport（9）：stdout/stderr 合并、rc 原样、TMP/TEMP=work_dir、缺失程序不 panic、预取消不落盘、超时/取消杀进程树且清理捕获文件、>16 MiB 截断标记、小输出不截断与非法 UTF-8 lossy、TMP 不可用回退。

### 2.2 Python 互操作 `tests/test_rust_device_interop.py`（21）

| 测试类 | 用例要点 |
|---|---|
| `ApkVersionOracleTests` | dist 两个真实 APK 与 `host/apkver.py` 一致：`dist/DroidExtend.apk`→(67, `3.0.0-beta.2`)，`dist/DroidExtend-unsigned.apk`→(9, `1.5.1`)；约 20 组合成 AXML 向量（UTF-8/UTF-16 字符串池、>127 字节 u8len、dtype 0x10/0x11/错误 dtype、重复属性覆盖、versionName raw/typed/缺失、越界索引、空/Unicode/emoji/长串/坏 UTF-8、无属性、非 manifest 首标签）与 oracle 逐项对拍；损坏 ZIP/截断/STORED；9 MiB 填充 manifest 为设计内差异（旧接受 / Rust 拒绝，见 OBS-04）。 |
| `DevicesOracleTests` | 11 组 `adb devices -l` 与旧 `Adb.devices`（monkeypatch `Adb.run`）对拍：普通/多设备/未知 state/无线 serial/emulator/CRLF/制表符/重复字段/banner/chatter/rc≠0。 |
| `ApkPlanOracleTests` | 15 组 dumpsys 输出与旧 `installed_version`/决策对拍，逐字校验 zh/en `suggestion`；含未安装（pm path 空或 rc≠0）、已安装但 dumpsys rc≠0、缺 APK、versionCode/versionName 顺序与畸形值。 |
| `ProbeOracleTests` | 旧 `session.py` 文案重建对拍（unauthorized 优先、wrong_state 拼接、无设备、ready 选择）zh/en；`--serial` 固定失败（错误码 1 + `device operation failed` + `serial_not_found` 文案 + stderr）；固定 offline/unauthorized；daemon banner（旧把 List 当设备，Rust 跳过）；adb rc≠0 的 `adb_failed`（zh/en `adb 没有应答：` 前缀）。 |
| `InfoOracleTests` | `getprop` 输出 9 组变体对拍旧 `phone_info`/`describe_phone`/`is_huawei`/`huawei_hints` zh+en；并断言只调用 `devices -l` 与 `shell getprop`。 |
| `ScreenOracleTests` | 15 组 wm/window/input 输出对拍旧 `display_info`/`physical_size`/`screen_portrait`（CRLF 归一）；人类输出与 JSON 字段（`display_info`、`physical_size {width,height}|null`、`screen_portrait bool|null`）逐项一致；覆盖 portrait/landscape、window rc≠0 回退 SurfaceOrientation（奇/偶/方形）、cur 不可解析回退、Override/裸尺寸、wm rc≠0、input rc≠0/缺失、零尺寸、多行。 |
| `CliContractTests` | `--help` rc0、子命令 `--help` rc0、缺子命令 rc2 精确 stderr、未知子命令/选项 rc2、JSON 用法错误 stdout 为 `json.dumps(indent=2, sort_keys=True, ensure_ascii=False)+'\n'` 且 stderr 为空、`apk-version` 缺失（人类 `unknown` rc1 / JSON rc1 + stderr `APK file not found\n`）、合法本地 APK rc0、失败路径不写用户数据目录（隔离 env 下仅忽略 Windows 自动创建的 `profile/AppData` 与 `localappdata/Microsoft` 空目录）。 |

## 3. 旧 Python 对拍结论

- **APK/AXML**：dist 两个真实 APK 与约 20 组合成向量与 `host/apkver.py` 一致（含异常 dtype 覆盖语义、重复属性后写覆盖、raw/typed versionName 优先级）。Rust 额外施加安全上限（单条目解压 8 MiB、压缩 4 MiB、中央目录 8 MiB，`apk/zip.rs:40-44,394-399`），超限归入未知版本（CLI 人类输出 `unknown: <path>`，stderr `unknown APK version`，rc1；JSON `ok:false,error:unknown APK version`），旧 Python 会接受 9 MiB 样本 — 设计内差异（OBS-04）。
- **devices 解析**：11 组正常输出与旧 `Adb.devices` 一致（label 双空格、字段、state 规范化、无线 serial）。3 处有意修复/差异见 OBS-01。
- **dumpsys/决策**：15 组与旧 `installed_version` 及决策表一致；`versionCode=0` 视为未知、name 不同但 code 相同→UpToDate、local code 为 0/None→UnknownVersion 均复刻。`versionCode=4294967296` 超出 u32，旧 Python 接受而 Rust 解析为 None→unknown_version（OBS-03）。
- **probe/session 文案**：zh/en 与 `host/session.py:789-829` 重建 oracle 逐字一致；daemon banner 行为差异见 OBS-01。
- **手机信息**：`getprop`/`describe_phone`/`is_huawei`/`huawei_hints` 9 组变体 zh+en 一致（含 `harmonyos=2.0` 不匹配 vendor、`HarmonyOS 2.0` 匹配）。
- **屏幕**：15 组与旧 `display_info`/`physical_size`/`screen_portrait` 一致（fake adb 输出含 CRLF，Rust 与 oracle 均在相同原始输出上运行）。

## 4. 发现（OBS / GAP / UNVERIFIED）

### 4.1 OBS（观察项，均非阻塞；除注明外为设计内兼容/修复）

- **OBS-01 devices 解析修复与旧行为差异**（`dx-device/src/devices.rs:97`）：(a) Rust 跳过 daemon banner、`List of devices attached`、`adb server ...`/`adb:` 闲聊行，旧仅 `splitlines()[1:]`——banner 场景旧会把表头变成伪造设备行 `List ... ?`（真实设备仍能被选中），Rust 只返回真实设备；(b) Rust 检查 adb rc≠0 → `adb failed (code N): ...`/`adb 没有应答：`，旧忽略 rc；(c) Rust `raw` 保留原始行未 trim，旧为 `line.strip()`；(d) `model:` 为空时 Rust label 回退 serial，旧 `rec.get('model', serial)` 返回空名。正常输出完全一致。
- **OBS-02 pinned serial 新语义**：`dx-app device --serial NOPE` 失败为 rc1、`error:device operation failed`、`user_message` 为“找不到序列号为 NOPE 的设备（检查数据线和 USB 调试）”（`dx-app/src/cli/device.rs:502` 起 `select`/`find_device_pinned`，`dx-device/src/devices.rs:350`），旧版无固定 serial 能力；pinned 不回落已验证。
- **OBS-03 缺 APK 时 apk-plan 仍查询手机**：旧 `_prepare_apk` 缺文件直接返回不调手机；Rust `apk-plan` 缺 APK 仍先 `is_installed`（调用 `pm path`）再给 `no_apk_file` 决策（`dx-app/src/cli/device.rs:1341`）。决策结果一致，但调用序列不同（`['devices -l','-s SER shell pm path com.droidextend']`）。versionCode > u32::MAX 差异见 §3（`apk/mod.rs:175`）。
- **OBS-04 APK 安全上限导致与旧 Python 的显式差异**：超限 manifest（9 MiB 解压）旧接受、Rust 拒绝并映射 unknown（`apk/zip.rs:40-44,394-399`；错误原文 `AndroidManifest.xml uncompressed size 9437194 bytes exceeds the 8388608 byte limit`）。建议在用户文档注明（对应 OBS-5）。
- **OBS-05 `DeviceEvent::render(lang)` 忽略 lang**（`messages.rs:279-280`）：返回含 zh/en 的 `LocalizedMessage`，调用方按 lang 取字；输出冻结文案全对。API 签名易误解，记为观察。
- **OBS-06 诊断行序/头尾**：以旧 `host/webui/core.py:566-609` 实际输出为准快照（`—— 连接诊断 ——` / `—— 诊断结束 ——`，无前导空格）；research §2.4 草稿中的缩进未采纳，与旧实际一致。`diagnose` 始终 rc0，行以 Error 级也走 stdout（`dx-device/src/diagnose.rs:472`）。
- **OBS-07 Windows 环境副作用**：在隔离 `USERPROFILE/LOCALAPPDATA` 下运行 `dx-app` 的任意命令（含 `--help`/未知子命令）时，Windows 会创建空的 `profile/AppData`、`localappdata/Microsoft` 目录；`DROIDEXTEND_HOME` 始终为空，未写 settings/log/data。
- **OBS-08 ProcessTransport 行为**（`dx-device/src/process.rs:27`）：捕获文件 `dx-adb-{pid}-{id}-{nanos}.log` 位于临时工作目录，成功/失败/超时/取消后均删除；超 16 MiB 追加 `\n[output truncated at 16 MiB]\n`；超时/取消用 `taskkill /F /T /PID` + kill + 有界回收（≤2s）；TMP 不可写回退 `std::env::temp_dir()`。
- **OBS-09 CLI 退出码/错误通道**：用法错误 rc2（人类 stderr 以 `dx-app device: <msg>\n\nRun 'dx-app device --help' for usage.`；JSON 模式 stdout 为 JSON、stderr 空）；运行期错误 rc1（人类：stdout 人类消息、stderr 诊断；JSON：stdout JSON 且 `apk-version` 缺失时 stderr 仍打印 `APK file not found`）。JSON pretty=indent 2、键排序、末尾换行、`ensure_ascii=False`。`dx-app device apk-version` 人类成功输出 `<path>: <versionName> (versionCode N)`。
- **OBS-10 PowerShell 真实 runner**：本机有 PowerShell，`powershell` 模块 3 个测试真实运行并通过（探测 12s、脚本 30s、超时/取消 kill 子进程、临时文件清理）。真实 runner 测试共用 pid 前缀，已用测试内互斥锁串行化（仅测试竞态）。

### 4.2 GAP

- **GAP-1（继承 research）**：阶段 2 未接入完整会话/投屏/触摸帧，设备级验证 ≠ 端到端重连（后续阶段 3/7）。
- **GAP-2（继承）**：无 UI 询问框；CLI 用 `--answer-update` 模拟，300s/模态框问题留阶段 7。
- **GAP-3（继承）**：驱动安装/设备管理器/提权操作不在阶段 2，仅诊断信息/常量。
- **GAP-4（继承）**：linkspeed/端口自动限速未实现。
- **GAP-5（验证覆盖分工）**：Python 互操作测试未重复覆盖 reverse/prepare/apk-install 的 CLI argv 序列与 diagnose CLI 行序、以及 ProcessTransport 超时/取消/残留——这些由 Rust `stage2_contract.rs` 的 fake/真实进程测试覆盖（本报告 §2.1）。

### 4.3 UNVERIFIED（需真机/外部样本，未伪造）

- 真机测试矩阵 §4.3（R-1..R-15）：真实 adb/手机下的 devices banner、reverse 保留第三方隧道（R5 真机 R-8）、UPDATE_INCOMPATIBLE 清数据（R9）、ROM dumpsys 差异（R13）、PowerShell 5.1 在目标机的中文代码页输出（R6）均未执行（本次无真机）。
- R16：仓库无已签名旧版/不同签名 APK 样本，未验证该样本路径。
- 旧 Python 测试套件 207 项由 lead 侧回归执行，本报告未重跑。

## 5. 结论与建议

1. 独立验证判定 **PASS**：74 个 Rust 契约测试 + 21 个 Python 对拍测试 + fmt/clippy 全绿；未发现需要修复的实现缺陷。
2. OBS-01/02/03/04 建议由文档负责人写入阶段 2 验收文档（devices 解析修复、pinned serial、缺 APK 查询序列、APK 上限与旧版差异、u32 versionCode 溢出）。
3. 真机矩阵（§4.3）、旧 207 项回归、以及 R16 样本在获得硬件/样本后由验收阶段补充。

## English Summary

- **Verdict: PASS** for independent stage-2 verification (task-21); no implementation defects found. All observed differences are either intentional legacy-compat/security choices (OBS-01..OBS-10) or real-device items left UNVERIFIED.
- **Tests**: `cargo test -p dx-device --test stage2_contract` → 74 passed, 0 failed; `tests/test_rust_device_interop.py` → 21 passed (68.9s); `cargo fmt --all -- --check` → exit 0; `cargo clippy -p dx-device -p dx-app --all-targets -- -D warnings` → exit 0.
- **Oracle parity**: dist APKs `(67, 3.0.0-beta.2)` and `(9, 1.5.1)`; ~20 synthetic AXML vectors; 11 devices outputs; 15 dumpsys/decision cases; probe/find wording (zh/en); 9 getprop/phone-info variants; 15 screen cases — all match legacy `host/apkver.py`, `host/adb.py`, `host/i18n.py` and reconstructed `host/session.py:789-829` / `host/webui/core.py:566-609`, except documented designed divergences: daemon-banner/rc/raw/empty-model parsing (OBS-01), pinned-serial failure (OBS-02), missing-APK plan still queries phone & u32 versionCode overflow (OBS-03), 8 MiB APK manifest limit (OBS-04).
- **Key deliverables**: `rust/dx-device/tests/stage2_contract.rs`, `rust/dx-device/tests/fixtures/fake_adb.cs`, `tests/test_rust_device_interop.py`, `docs/evidence/stage2/verifier-report.md`.
- **Remaining**: real-device matrix (R-1..R-15), legacy 207-test regression (lead), signed-APK sample (R16).
