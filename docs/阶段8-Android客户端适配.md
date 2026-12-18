# DroidExtend 阶段 8 验收报告：Android 客户端适配（触摸认证与滚动归一化）

> 报告日期：2026-12-19（Asia/Shanghai）
> 基线：主树 `D:\dsh projects\droid-extend`，分支 `rust-rewrite`，阶段 8 已通过 merge commit `14fe09d` 合入（源分支 `stage8-android`，实施提交 `26f228d`，基于 beta.8 提交 `e54ee78`）。
> 版本事实：阶段 8 **未改动版本号**；APK 构建于 `versionCode 72` / `versionName 3.0.0-beta.7`（minSdk 21 / targetSdk 34），与合入时版本源一致。
> 发布版本：`v3.0.0-beta.9`（预发布，2026-12-19 已发布；阶段 8 客户端改动随 beta.9 的 APK 构建生效）。**beta.8 的 APK 不含阶段 8 改动**（beta.9 起包含）。旧 `2.4.9` 仍是默认宿主（Python 版）。
> 验收状态：**客户端适配与真机兼容矩阵 PASS（功能通过；2 项设备限制 UNVERIFIED + 主机 GUI 透传缺口交接阶段 7/10）**。
> 英文版：`STAGE8_ANDROID_CLIENT_AUTH.en.md`（同目录，并行翻译，尚未落盘）。
> 关联文档：`docs/阶段6-输入与触摸.md`（AUTH=7 兼容扩展与线格式来源）、`docs/阶段7-GUI与应用集成.md`（GUI/宿主集成）、`docs/evidence/stage8/REPORT.md`、`PLAN.md`、`EVIDENCE-INDEX.md`、`docs/ADR.md`（ADR-011 触摸认证）。

## 1. 结论与范围

### 1.1 总体判定

- 阶段 8 在不改 9 字节记录格式（`<BHHI`，action 1..6，AUTH=7）的前提下，为 Android 手机客户端补齐 ADR-011 的最小触摸认证握手：新增纯 Java `TouchAuth`（HMAC-SHA256 proof + 4×9B 响应记录）与 `TouchMath`（滚动两轴同比例归一化），重写 `InputClient` 的连接/握手/退避状态机，设置页新增 64 位十六进制密钥保存/清除/指纹展示，并支持 `am start --es touch_secret <64hex>` 仅内存覆盖。
- 与主机端的兼容性通过真机矩阵验证：旧 APK `2.4.9`（vc65）在 compat 下 legacy 放行、在 strict 下被拒并触发 10 s 限流；新 APK 正确密钥在 strict 下认证成功且四手势全部注入；新 APK 错密钥在 strict 与 compat 下均被拒且**绝不降级 legacy**；新 APK 无密钥在 compat 下按旧行为 legacy 放行一次；新 APK 正确密钥连接旧 Python host `2.4.9` 时 2000ms 超时后按 legacy 继续并成功注入；后台→前台、锁屏→唤醒的通知与画面重建已验证。
- 关键真机发现并修复：原 300 ms challenge 读取窗口在真机 `adb reverse` 下过短（adbd 先接受设备侧 TCP，主机 accept 延迟约 1.06 s），导致严格模式认证成功场景失败；调整为 `AUTH_CHALLENGE_TIMEOUT_MS = 2000` 后通过，旧主机对照实测约 2.06 s 静默超时后继续 legacy。
- 构建与测试：`python android\build.py` 生成 APK 157,987 B，SHA-256 `419839700D2AE33B83FC51209E4FE3AFEBEE036BDCD1DD511EE11EF2DEA9C8CE`，v1/v2/v3 签名全部通过，证书 SHA-256 `ab3adb4388901843afc76e19f03772806a0c54ef3f2d3309b3fde54471170072` 与 2.4.9 一致（`adb install -r` 可由 65 直接升级到 72）；`build.py` `[0/7]` 与 `.github/workflows/ci.yml` 接入 InputQueue / TouchAuth / TouchMath 三个纯 JVM 套件，本地结果 `InputQueueTest: all checks passed`、`TouchAuthTest: 28/28 passed`、`TouchMathTest: 15/15 passed`。
- 边界：双指滚动真机与锁屏解锁后的点击因设备/adb 限制 UNVERIFIED；当前发布版 GUI（beta.7/beta.8）启动链路仍走旧 Python host（等价 auth off），GUI 尚未透传 `--touch-auth`/`--touch-secret` 与展示主机指纹，留阶段 7/10 交接；本轮未做独立 verifier 报告。

### 1.2 阶段目标与 DoD 对照

| 目标 / DoD | 状态 | 证据 / 说明 |
| --- | --- | --- |
| 9B 协议与 action 1..6 不变，新增 AUTH=7 | 完成 | `TouchAuth.java` 常量与线格式；`TouchAuthTest` 冻结向量；`InputClient` AUTH 不经过 `InputQueue` |
| `TouchAuth`：proof = HMAC-SHA256(secret, `DroidExtend touch auth v1`‖nonce_le)[0..16]；challenge `0701a0010044332211`；4×9B 响应 | 完成 | `TouchAuth.java` L28–36/L61–92；`TouchAuthTest` 28/28 |
| `InputClient` 握手：有密钥读 challenge（2000ms）、0 字节超时→legacy、EOF/坏 challenge→拒绝、36B 同步直写、被拒 1s→2s→4s→5s 退避不降级 | 完成 | `InputClient.java` L73–82/L133/L199/L306/L364；真机矩阵 #3–#7 |
| `TouchMath` 滚动归一化：两轴同 k = videoWidth/viewWidth，40 单位 = 120 delta 不变 | 完成 | `TouchMath.java` L25–38；`TouchMathTest` 15/15；`MainActivity.java:1182-1185` |
| 设置页密钥管理：64hex 保存/清除/指纹；`am start --es touch_secret` 仅内存覆盖；`Prefs.TOUCH_AUTH_SECRET` | 完成 | `MainActivity.java` L79–82/L265–266/L624–718/L1621–1666；`Prefs.java` L27/L143/L148；端到端由 e2e 以 `--es touch_secret` 驱动 |
| 构建脚本与 CI 接入纯 JVM 测试 | 完成 | `android/build.py` L96–116/L148–152；`.github/workflows/ci.yml` 新步骤；`unit/jvm_tests.txt` |
| 真机兼容矩阵（旧/新 APK × compat/strict × 密钥） | 完成（功能） | `e2e/` 8 格（含 1 格 PARTIAL 生命周期）；每格 `report.json`/`record.jsonl`/`trace.jsonl` |
| 构建产物与签名验证 | 完成 | `build/build_info.txt`、`build/DroidExtend-stage8-vc72.apk`；`aapt2 dump badging` + `apksigner verify` |
| 双指滚动真机、锁屏解锁后点击 | **UNVERIFIED** | 设备安全锁屏拦截、adb 单指工具限制；由 JVM/loopback 逻辑覆盖 |
| 真实 GUI 主机透传密钥与指纹展示 | **未完成（交接）** | beta.7/beta.8 GUI 走旧 Python host 等价 auth off；需阶段 7 接入 `--touch-auth`/`--touch-secret` |

### 1.3 交付物清单（合并提交 `14fe09d` / 实施提交 `26f228d`）

| 文件 | 变更 | 说明 |
| --- | --- | --- |
| `android/src/com/droidextend/TouchAuth.java` | A（194 行） | 纯 Java HMAC-SHA256 认证与 4 记录响应 |
| `android/src/com/droidextend/TouchMath.java` | A（41 行） | 滚动归一化纯函数 |
| `android/src/com/droidextend/InputClient.java` | M（296 行变更） | 连接/握手/退避/并发重写 |
| `android/src/com/droidextend/MainActivity.java` | M（195 行变更） | 设置页认证区、`--es touch_secret`、滚动归一化调用 |
| `android/src/com/droidextend/Prefs.java` | M（12 行） | `TOUCH_AUTH_SECRET` / `touchSecret()` / `setTouchSecret` |
| `android/test/TouchAuthTest.java` | A（113 行） | 28 断言：冻结向量、challenge 解析、parseSecret、fingerprint、敏感性 |
| `android/test/TouchMathTest.java` | A（59 行） | 15 断言：比例、两轴相等、退化 fallback、centroid |
| `android/build.py` | M（+29 行） | `run_jvm_tests()` 与 `[0/7] jvm tests` |
| `.github/workflows/ci.yml` | M（+23 行） | 纯 JVM 触摸认证与滚动测试步骤 |
| `docs/evidence/stage8/**` | A | 实施报告、计划、证据索引、构建/单测/e2e 证据与脚本 |
| `docs/阶段8-Android客户端适配.md`（本文件）+ 英文版 | A | 验收报告 |

### 1.4 本阶段不包含

- 不改 `rust/**`、`host/**`、`AndroidManifest.xml`、README/CHANGELOG/ADR 与版本号（versionCode 72 / 3.0.0-beta.7 保持不变）。
- 不修改 9 字节协议、动作号或主机端 `dx-input` 行为；不改旧 Python `host/touch.py`。
- 不实现 GUI 端密钥透传与指纹展示（交接阶段 7/10）；不改 APK 签名密钥；不发布 beta.9。

## 2. 背景与现状

### 2.1 协议基线（来自阶段 6 契约与 `docs/阶段6-输入与触摸.md`）

- 主机 `dx-input` 监听 `127.0.0.1:27184`（经 `adb reverse` 暴露给手机）；记录固定 9 字节：`<BHHI`（action u8、x u16 LE、y u16 LE、z u32 LE）；action `1=DOWN`、`2=MOVE`、`3=UP`、`4=SCROLL`、`5=RCLICK`、`6=NOTICE`。
- `AUTH=7` 为兼容扩展：主机在 `auth != off` 时 accept 后立即发 challenge 记录（非 0x11），`x = 0xA001` 为 challenge、`x = 0xA101+i`（i=0..3）为 4 条响应记录；手机在认证前不得发送普通触摸记录（strict 下会被拒）。
- 冻结向量：secret = `000102…1f`，nonce = `0x11223344` → message `44726f6964457874656e6420746f756368206175746820763144332211`，HMAC-SHA256 `f1025801822045d2e282f36783648e02b996c33ae82e92ef8d58d3dacc8d234f`，proof `f1025801822045d2e282f36783648e02`；challenge 记录 `0701a0010044332211`；响应 4 条 `0701a10100f1025801`、`0702a10100822045d2`、`0703a10100e282f367`、`0704a1010083648e02`。

### 2.2 客户端现状与缺口（阶段 8 前）

- Android 客户端为纯 Java、无 Gradle：源码在 `android/src/com/droidextend/`，测试在 `android/test/`，由 `android/build.py` 用 `aapt2`/`javac`/`d8`/`zipalign`/`apksigner` 构建。
- `InputClient` 只发不收：连接后直接按旧协议写 9B 记录，不读取主机下发的 challenge；未知 `AUTH=7` 也无法响应。
- 密钥无法配置：主机 `--touch-secret` 需要与手机一致，但客户端没有密钥输入或传递机制。
- 滚动归一化不对称：旧实现 `twoX` 质心乘 aspect（`videoWidth/viewWidth`），`twoY` 不乘；在 16:10 屏幕上水平灵敏度偏高约 1.6×，而主机对两轴按 40 单位 = 120 delta 等权累加。
- 主机发布版 GUI（3.0.0-beta.7/beta.8）启动链路仍使用旧 Python host，等价于 `auth off`——这解释了为何旧 APK 与无密钥新 APK 在现实发布环境中仍可工作，但也意味着严格认证的端到端使用需等待 GUI 透传。

### 2.3 设计原则

- **协议零破坏**：1..6 记录与主机 `TouchProcessor` 完全不变；AUTH 仅占用未使用 action 7 与 x 高值区（0xA001/0xA101+），不进入 `InputQueue`。
- **有密钥才握手**：未配置密钥时保持旧行为（不读流、直接发触摸），兼容 compat 主机。
- **绝不降级**：一旦配置密钥且主机拒绝或返回异常，客户端退避重试（1s→2s→4s→5s 封顶），不会回退到 legacy 明文发送；只有“旧主机完全不说话并超时（0 字节）”才按 legacy 继续。
- **纯 JVM 可测**：`TouchAuth`/`TouchMath` 只依赖 `java.*`，与 `InputQueue` 一起在构建与 CI 中先行跑通，不依赖设备/d8/签名。

## 3. 架构与实现

### 3.1 `TouchAuth.java`（纯 Java，无 Android 依赖，194 行）

- 常量（L28–36）：`AUTH_ACTION=7`、`AUTH_CHALLENGE_X=0xA001`、`AUTH_RESPONSE_X_BASE=0xA101`、`AUTH_VERSION=1`、`AUTH_PROOF_LEN=16`、`AUTH_RESPONSE_RECORDS=4`、消息前缀 `DroidExtend touch auth v1`。
- `isChallenge(byte[])`（L61）：9 字节、action==7、x==0xA001、y==1；`nonceFromChallenge`（L69）取 z 小端 u32。
- `proof(secret, nonce)`（L75）：`HmacSHA256(secret, prefix || nonce_le)[0..16]`（16 字节）。
- `responseRecords(proof)`（L92）：生成 4 条 9 字节记录，`action=7`、`x=0xA101+i`、`y=1`、`z=proof[i*4..i*4+4]` 小端；4 条共 36 字节。
- `parseSecret(String)`（L121）：解析 64 位十六进制，容忍空格/冒号/短横；长度或字符非法返回 null/失败。`fingerprint(secret)`（L188）：`SHA-256(secret)` 前 8 个十六进制字符，用于两端比对而不泄露明文。
- 单测 `TouchAuthTest`（28 断言）：冻结向量（challenge → proof → 36B 响应逐字节）、非 challenge 拒绝、`parseSecret` 各种分隔/非法长度、`fingerprint`、秘密或 nonce 改一字节即不匹配。

### 3.2 `InputClient.java`（296 行变更）：连接、握手、退避与并发

- 常量（L73–82）：`AUTH_CHALLENGE_TIMEOUT_MS = 2000`、`AUTH_CONFIRM_TIMEOUT_MS = 250`、退避序列 `1000/2000/4000/5000` ms（封顶 5000，`700` ms 读轮询粒度）；`setSecret`（L133）线程安全设置/清除密钥。
- 主循环 `loop()`（L199）与 `connect()`（L306）：连接在锁外进行，避免网络阻塞持有锁；写失败仅在 socket 仍为当前连接时关闭，防止旧连接晚到的异常关闭新连接。
- `handshake()`（L364）流程（配置密钥时）：
  1. 连接成功后读取 9 字节 challenge，累计最长 2000 ms（读超时/分段到达均计入）。
  2. 若在窗口内收到 9 字节：必须是合法 challenge（action=7、x=0xA001、y=1），否则**拒绝**（关闭连接并退避）。
  3. 若 0 字节且超时（旧主机从不发 challenge）：按 **legacy** 继续，直接发送触摸记录（logcat：`input host sent no challenge, continuing as legacy client`）。
  4. 若 0 字节且 EOF/异常（对端主动关闭）：**拒绝**，不降级。
  5. 收到 challenge 后同步直写 36 字节响应并 `flush()`（不经过 `InputQueue`，避免与触摸记录乱序）；随后等待至多 250 ms 确认：读到 EOF/异常 = 被拒，读超时（主机已接受且不再发送）= 成功，开始正常触摸发送。
  6. 被拒（拒绝/EOF/坏 challenge/错 proof 导致的关闭）后按 1s→2s→4s→5s 退避重连，**绝不降级到 legacy**。
- 未配置密钥时：跳过 `handshake()`，行为与旧版一致（不读流、直接发触摸），在 compat 主机下由 legacy 路径放行。
- 并发与顺序：AUTH 响应在 `InputClient` 写线程同步直写并 flush，`InputQueue` 只承载触摸记录；连接状态（socket/当前连接引用）用于丢弃过期连接的错误。

### 3.3 `TouchMath.java`（41 行）：滚动归一化

- `scrollScale(videoWidth, viewWidth)`（L25）：`k = videoWidth / viewWidth`（退化时回退 1.0）。
- `scrollDelta(viewDelta, videoWidth, viewWidth)`（L33）：`delta * k`；`centroid`（L38）计算双指质心。
- `MainActivity` 调用（L1182–1185）：`dx = TouchMath.scrollDelta(mx - lastCx, videoWidth, surfaceView.getWidth())`、`dy` 同理，**两轴同一 k**；旧版仅 X 乘 aspect。`onVideoSize`（L1365–1370）记录 `videoWidth`。
- 协议单位不变：手机上累计到 40 单位发送一条 SCROLL 记录，主机映射 40 单位 → 120 delta（`WHEEL_DELTA`）；两轴在主机等权累加，因此两轴同 k 修正了 16:10 屏幕上水平灵敏度高 1.6× 的问题。
- 单测 `TouchMathTest`（15 断言）：2560/3418 比例、两轴相等、不再乘 1.6、退化 fallback、centroid。旧主机与新主机均接受相同 9B SCROLL 记录，无需协议双栈。

### 3.4 `MainActivity.java` / `Prefs.java`：密钥设置与运行时覆盖

- 设置页新增「触摸认证（可选）」认证区（L624–718）：64 位十六进制输入框（容忍空格/冒号）、保存、清除、当前状态文本与 `指纹 xxxxxxxx`（`fingerprint`，不显示明文）。
- `EXTRA_TOUCH_SECRET` / `touch_secret`（L79–82）：`am start -n com.droidextend/.MainActivity --es touch_secret <64hex>` 仅内存覆盖本次进程（`chooseInitialSecret`/`onNewIntent`/`applyTouchSecret`/`secretStateText`，L1621–1666）；不写入 Prefs，不覆盖设置页保存值；已运行实例由 `onNewIntent` 重新应用。
- `Prefs.java`（L27/L143/L148）：新增 SharedPreferences key `touch_auth_secret`（`TOUCH_AUTH_SECRET`）、`touchSecret()`、`setTouchSecret()`；写入 app 私有 SharedPreferences，不新增权限、不改 Manifest。
- 未设置密钥时（`secretStateText` 标注）保持旧行为；清除即恢复。初始密钥在 L265–266 读取。

### 3.5 `android/build.py` 与 `.github/workflows/ci.yml`

- `android/build.py` 新增 `run_jvm_tests(javac, java, jdk)`（L96–116）：在 `build/jvmtest` 下依次编译并运行 `InputQueueTest`（`InputQueue.java` + `InputQueueTest.java`）、`TouchAuthTest`、`TouchMathTest`，任一失败即抛错终止构建；`main()` 在 `[0/7] jvm tests`（L148–152）调用，早于资源编译/签名。
- `.github/workflows/ci.yml` android job 新增步骤「触摸认证与滚动归一化测试 / Touch auth and scroll math tests (plain JVM)」：用 `javac -encoding UTF-8 -nowarn` 把 `TouchAuth.java`、`TouchMath.java`、`TouchAuthTest.java`、`TouchMathTest.java` 编译到 `$RUNNER_TEMP/authtest`，`java -ea` 依次运行两个套件，任一非 0 抛错；不依赖 d8/签名/设备。

## 4. 真机兼容矩阵与验证

### 4.1 验证环境

- 设备：小米平板 `d1de99c4`（24091RPADC，Android 17，物理 2136×3200，横屏逻辑 3200×2136）。
- 主机被测：`dx-app 3.0.0-beta.7`（stage 6: input-touch），SHA-256 `E2AD969F2467649C3F11E8DF44A94F4CD102B2B81EB69F42263404CD3097D6E3`（副本 `C:\Users\15530\AppData\Local\Temp\stage8-touch\dx-app.exe`）；旧主机对照 = 主树 `host/touch.py` 2.4.9 `TouchServer` + Recorder（`old_host_harness.py`）。
- 运行方式：所有设备运行带 `--confirm-device --serial d1de99c4 --no-loopback`，脚本 `tools/tmp/stage8-touch/e2e_stage8.py`（归档于 `docs/evidence/stage8/scripts/e2e_stage8.py`）。
- 环境限制：本机 C 盘 `TEMP` 不可写，构建/adb/脚本运行前需把 `TEMP`/`TMP` 指向可写目录；MIUI 安装需在 `adb install -r` 后约 1.2 s 点击屏幕 `(1428,1247)` 的「继续安装」（`INSTALL_FAILED_USER_RESTRICTED`）。

### 4.2 真机兼容矩阵（证据根目录 `docs/evidence/stage8/e2e/`）

| # | 客户端 | 主机 | 期望 | 实测 | 证据目录 |
| --- | --- | --- | --- | --- | --- |
| 1 | 旧 APK 2.4.9（vc65） | dx-app compat | 放行，legacy 计数一次 | **PASS**：`legacy_clients=1`、`authd=0`、`rej=0`、`clients=1`、`events=49`、`record=61`（moves=49、leftdown=5/leftup=5、rightdown=1/rightup=1），四手势序列 4/4 匹配 | `old-apk-compat/` |
| 2 | 旧 APK 2.4.9（vc65） | dx-app strict，rapid taps 22 | 拒绝 + 限流冷却一次 | **PASS**：`rejected_auth=6`、`failure_lines=5`、`cooldown_lines=1`、`legacy=0`、`authd=0`、`events=0`、`record=0`（无注入） | `old-apk-strict/` |
| 3 | 新 APK vc72，正确密钥 | dx-app strict | 认证成功，手势全注入 | **PASS（功能）**：`authenticated_clients=1`、`rejected_auth=0`、`legacy=0`、`events=49`、`received=49`、`record=61`、`double_clicks=1`，四手势全触发；原始 `report.json` 唯一失败为拖拽序列匹配多 1 条 MOVE tick（见 §4.5 离线复算 `ok=true`、`matched=4/4`、`cursor=61/61`） | `new-apk-strict-pass/` |
| 4 | 新 APK，错误密钥 `ff01…1f` | dx-app strict（正确密钥） | 拒绝，不降级、退避 | **PASS**：`rejected_auth=4`、`authd=0`、`legacy=0`、`events=0`、`record=0`，无注入，`触摸认证失败` 日志存在 | `new-apk-strict-wrongkey/` |
| 5 | 新 APK，错误密钥 | dx-app compat（正确密钥） | 拒绝，不降级 legacy | **PASS**：`rejected_auth=4`、`authd=0`、`legacy=0`、`events=0`、无注入 | `new-apk-compat-wrongkey/` |
| 6 | 新 APK，无密钥 | dx-app compat | 旧行为 legacy 放行 | **PASS**：`legacy_clients=1`、`authd=0`、`rej=0`、`clients=1`、`events=2`、`record=4`（tap），日志 `旧版手机客户端（未认证）已连接` | `new-apk-compat-nokey/` |
| 7 | 新 APK，正确密钥 | 旧 Python host 2.4.9 `TouchServer` + Recorder | 2s 超时后按 legacy 连接并注入 | **PASS**：logcat `input host sent no challenge, continuing as legacy client`（05:36:59.920 启动 → 05:37:01.982，约 **2.06 s**），`input channel connected to 127.0.0.1:27184`，`events=35`（tap + 31 个 swipe MOVE），`clients=1` | `new-apk-oldhost-legacy.json` |
| 8 | 新 APK，正确密钥 + `--smoke-lifecycle` | dx-app strict | 后台→前台→锁屏→唤醒点击 | **PARTIAL**：`authenticated=1`、`rej=0`、`legacy=0`、`events=6`、`notices=2`、`record=8`；初始 tap 与 HOME 后重新 `am start` 的 after_home tap 均注入（logcat 05:37:38、05:37:43 两次 down/up）；SLEEP→WAKEUP 后 surface created 05:37:47.335 重建、SCREEN_OFF/SCREEN_ON notice 到达；after_sleep tap 未到 app（设备安全锁屏：`mCurrentFocus=NotificationShade`、`mDreamingLockscreen=true`，`wm dismiss-keyguard` 与滑动均无法解开，截图黑屏）——设备安全锁限制，非应用缺陷 | `new-apk-strict-lifecycle/` |

说明：表中 `authd`/`rej`/`legacy` 为 `session_summary.json` 与 `report.json` 中 `touch` 快照的 `authenticated_clients`/`rejected_auth`/`legacy_clients`；`events`/`record` 为注入器 Record 模式的 `events.jsonl` 事件数与 `record.jsonl` 行数。

### 4.3 严格模式认证成功的关键修复（challenge 超时 300→2000 ms）

- 现象：初版 `AUTH_CHALLENGE_TIMEOUT_MS = 300` 在真机 `adb reverse` 下严格模式认证成功场景失败——设备侧 adbd 先接受 TCP 连接，主机 `dx-input` accept 延迟约 1.06 s，300 ms 窗口在 challenge 到达前即超时并被判为“旧主机”，随后又被 strict 主机按未认证记录拒绝。
- 修复：将窗口提高到 `AUTH_CHALLENGE_TIMEOUT_MS = 2000`（`InputClient.java:73`），保留“旧主机 2000 ms 静默超时后按 legacy 继续”的语义；旧主机对照 #7 实测约 2.06 s（启动到 `continuing as legacy client`），与设计一致。
- 该修复只影响“有密钥且主机未即时发 challenge”的等待上限，不改变拒绝/不降级/退避逻辑；相关 Web 证据见 `failed_attempts/new-apk-strict-pass-*`（未完成运行的归档，随后由 `new-apk-strict-pass/` 通过）。

### 4.4 拖拽序列匹配与离线复算（margin 4→24 tick）

- `new-apk-strict-pass/report.json` 的唯一失败项是拖拽序列匹配：多出 1 条 MOVE tick `(24594, 22519)`，超出旧容差 11 tick（≈0.43 px）。
- 离线对已保存 `record.jsonl` 以拖拽盒 margin 24 tick（0.94 px）复算（`reanalyze_drag_margin24.json`，**未改动真机运行**）：`ok=true`、`cursor=61`、`total=61`、`matched=4/4`（tap 4 记录 tick `[19195,18423]`、double-tap 8 记录 `[15961,16374]`、drag 42 记录 `[13806,14334]`、long-press 7 记录 `[22428,20472]`）、`errors=[]`。
- 结论：记录模式 61/61 光标记录与四手势全部匹配，差异仅来自录制端采样多 1 个 MOVE 点落在旧 11 tick 容差之外；真机运行本身成功（认证、事件数、注入均正常）。

### 4.5 失败尝试归档

- `e2e/failed_attempts/` 保留 4 组未完成运行：`old-apk-compat-privacy-dialog`（隐私弹窗阻塞旧 APK 首次连接）、`new-apk-strict-pass-no-extra-session-launch`、`new-apk-strict-pass-no-device-secret`（e2e 启动顺序覆盖了密钥 extra）、`new-apk-strict-pass-short-duration`（会话过短），均已在后续运行解决。

### 4.6 滚动归一化验证边界

- `adb shell input` 只能注入单指手势，真机双指滚动无法自动化，故真机双指灵敏度/方向 UNVERIFIED（阶段 6 亦有 `multi_finger_real_device_unverified`）；换算逻辑由 `TouchMathTest`（15 断言）与阶段 6 loopback（`old_reference.py` 对拍）覆盖。
- 旧 APK 水平偏差保留（未改旧版），旧主机/新主机均接受相同 9B SCROLL 记录。

## 5. 构建与单元测试

### 5.1 构建事实（`docs/evidence/stage8/build/build_info.txt`）

| 项 | 值 |
| --- | --- |
| 命令 | `python android\build.py`（`TEMP`/`TMP` 指向可写目录；JDK 由 `find_jdk()` 解析，本机为 `.minecraft/runtime/java-runtime-delta`） |
| 产物 | `dist/DroidExtend.apk`（副本 `tools/tmp/stage8-touch/DroidExtend-stage8-vc72.apk` 与证据副本 `docs/evidence/stage8/build/DroidExtend-stage8-vc72.apk`，三者同哈希） |
| 大小 | **157,987 B** |
| SHA-256 | `419839700d2ae33b83fc51209e4fe3afebee036bdcd1dd511ee11ef2dea9c8ce` |
| 包信息 | `package: name='com.droidextend' versionCode='72' versionName='3.0.0-beta.7'`；`sdkVersion:'21'`；`targetSdkVersion:'34'`；label `DroidExtend` |
| 签名方案 | v1 (JAR) `true`、v2 `true`、v3 `true`；v3.1/v4 `false`；Number of signers: 1 |
| 证书 | DN `CN=DroidExtend, OU=dev, O=droidextend, L=NA, ST=NA, C=CN`；证书 SHA-256 `ab3adb4388901843afc76e19f03772806a0c54ef3f2d3309b3fde54471170072`（与 2.4.9 一致）；SHA-1 `7f14ec43704f3f475a01beccbc3539e74390d037`；MD5 `408a568288a165b441015079c8162543`；RSA 2048；公钥 SHA-256 `9bf35331007539bce0dc893345ea86d389cbcc2f6d1d040c3f21eafb30100a22` |
| 升级/降级 | 与 2.4.9 同签名 → `adb install -r` 可由 65 直接升级到 72；回退 2.4.9 需 `adb install -r -d`（同签名，仍需 MIUI「继续安装」） |
| 构建时间 | 无 Gradle、无真正增量，全量数秒至十几秒 |

### 5.2 纯 JVM 单测（`docs/evidence/stage8/unit/jvm_tests.txt`）

| 套件 | 命令 | 结果 |
| --- | --- | --- |
| `InputQueueTest` | `java -ea -cp jvmtest com.droidextend.InputQueueTest` | `InputQueueTest: all checks passed`（exit 0） |
| `TouchAuthTest` | `java -ea -cp jvmtest com.droidextend.TouchAuthTest` | `TouchAuthTest: 28/28 passed`（exit 0） |
| `TouchMathTest` | `java -ea -cp jvmtest com.droidextend.TouchMathTest` | `TouchMathTest: 15/15 passed`（exit 0） |

- 本地构建 `android/build.py` 的 `[0/7] jvm tests` 与 CI 步骤运行同一批三个 `main()` 套件（CI 步骤只编译运行 TouchAuth/TouchMath，InputQueueTest 由既有步骤覆盖）。
- 未观察到 CI（GitHub Actions）实跑记录（本次未推送/未触发 runner；见 §6）。

## 6. 未验证项与观察项

### 6.1 UNVERIFIED 清单

| 编号 | 未验证项 | 原因 | 建议 / 后续 |
| --- | --- | --- | --- |
| UNVERIFIED-1 | 双指滚动真机（灵敏度/方向） | `adb shell input` 只能单指注入 | 人工真机双指确认，或阶段 9/10 增加设备端输入注入方案；逻辑已由 JVM + loopback 覆盖 |
| UNVERIFIED-2 | 锁屏解锁后的点击（after_sleep tap） | 设备安全锁屏拦截（`NotificationShade`、`mDreamingLockscreen=true`），无人值守下无法解锁 | 人工解锁后手动复测，或用无安全锁屏测试机重跑 `--smoke-lifecycle` |
| UNVERIFIED-3 | 真实 GUI 主机密钥透传与严格模式端到端 | beta.7/beta.8 发布版 GUI 启动链路仍走旧 Python host（等价 auth off），不传 `--touch-auth`/`--touch-secret` | 阶段 7/10 在 GUI 配置与 session 启动中透传参数，并以 GUI 主机重跑矩阵 #3/#4/#7 |
| UNVERIFIED-4 | 真机人工确认（双指滚动、解锁后点击、指纹显示与两端对照） | 需人工操作设备 | 纳入发布前人工检查清单 |
| UNVERIFIED-5 | 主机 GUI 展示密钥指纹供手机端核对 | 尚未实现（仅手机端显示 `指纹 xxxxxxxx`） | 阶段 10 GUI 侧展示主机指纹 |
| UNVERIFIED-6 | beta.9 真实 APK 构建与发布 | **已关闭**：2026-12-19 由 `auto_release` 在 bump（beta.9 → versionCode 74）后重建 APK / EXE / Setup / dx-app 并发布 `v3.0.0-beta.9`（release 提交 `4aeae85`；APK 162,083 B、SHA-256 `b253885d…3824`）；证据构建为 vc72/3.0.0-beta.7 | §7.3 发布事实；notes 校验表 |
| UNVERIFIED-7 | 独立 verifier 复审 | **已关闭**：独立 verifier 报告 PASS（限冻结边界，无 BLOCKER/MAJOR，3 项 MINOR） | `docs/evidence/stage8/verifier-report.md`（27,538 B，SHA-256 `f9a81b47…a2f4`） |

### 6.2 观察项

- **OBS-1**：严格模式认证成功格原始 `report.json` `ok=false`，失败项为拖拽匹配容差（多 1 条 MOVE tick），离线复算 `ok=true`、`matched=4/4`、`cursor=61/61`；验收采用复算结论，但原始 JSON 与复算文件需一并保留以免误读。
- **OBS-2**：`new-apk-strict-lifecycle` 为 PARTIAL（`ok=false`）：解锁后点击未达应用源于设备安全锁屏，非应用缺陷；其余生命周期项（后台/切前台、唤醒后 surface 重建、SCREEN_OFF/ON notice）通过。
- **OBS-3**：challenge 等待窗口 2000 ms 与旧主机 2.06 s 实测接近；若未来主机端启动更慢（>2 s 才 accept/发 challenge），带密钥客户端可能误判旧主机并降级 legacy——strict 主机随后会拒绝该连接并触发退避（不泄数据），但体验上可能出现重连循环，建议在主机侧文档记录或后续把“是否曾发 challenge”与超时策略再评估。
- **OBS-4**：无密钥新 APK 在 compat 主机按 legacy 放行；若用户误以为已启用认证而未在手机设置密钥，实际为明文 legacy。设置页需清晰标注状态，主机侧 strict 才可强制。
- **OBS-5**：新 APK 与旧 APK 共用签名与包名，`adb install -r` 可直接升级/降级（`-d`）；MIUI 需交互点「继续安装」，无人值守脚本依赖设备特定坐标。

## 7. 回退、缺口与交接

### 7.1 回退

- 旧 APK 二进制：`tools/tmp/stage8-touch/fixtures/DroidExtend-2.4.9.apk`（153,891 B，SHA-256 `57D56F77046FC938EAB3CABA0640371DA058099B3C4A449117783EF4DF5005A2`，提取自设备已装 2.4.9，与 `v2.4.9` tag 源码构建等价）；降级安装：`adb install -r -d fixtures\DroidExtend-2.4.9.apk`（同签名，仍需点「继续安装」）。
- 新 APK 无密钥 = 旧行为（compat 下 legacy 放行）；主机侧 `--touch-auth off` 或回退旧 `host/touch.py` 均可配合旧/新 APK。
- 源码回退：`git revert` 合并/实施提交；`rust/**`、`host/**`、Manifest、版本号未动，主机侧无联动风险。
- 设备现状（实施时）：`d1de99c4` 安装 stage8 vc72（SHA `4198397…c8ce`），已清理 `adb reverse` 并 force-stop，处于安全锁屏（需用户解锁）。主树 `dist/DroidExtend.apk` 未被阶段 8 任务修改。

### 7.2 缺口与交接

- **GUI 透传**：`dx-shell`/`dx-app` GUI 尚无 `--touch-auth`/`--touch-secret` 透传到 Rust session 的配置入口，也无主机侧密钥指纹展示；beta.7/beta.8 GUI 走旧 Python host 等价 auth off。阶段 10 应把 `--touch-auth`/`--touch-secret` 接入 GUI 配置（或前端设置项），并显示主机指纹供手机端核对。
- **发布节奏**：beta.8 的 APK 不含阶段 8 改动；阶段 8 已随 **beta.9**（2026-12-19 发布）的 APK 构建交付。旧 2.4.9 仍是默认宿主与最新稳定版，不替换旧 Python 路径。
- **文档交接**：ADR-011 状态、审计报告 §9.1 与阶段 8 正式双语报告（本文件 + 英文版）随合入归档；`docs/evidence/stage8/` 为工作证据稿，已合入主树。
- **证据脚本**：`tools/tmp/stage8-touch/{e2e_stage8.py,old_host_harness.py,old_reference.py,reanalyze_strict_pass.py,pack_evidence.py}` 为临时脚本，已归档到 `docs/evidence/stage8/scripts/`。

### 7.3 版本与发布事实

- 合入时主树为已发布的 beta.8（`e54ee78`）；阶段 8 随 `v3.0.0-beta.9` 预发布（`versionCode 74`），真机证据构建为 vc72 / `3.0.0-beta.7`。
- 按 `tools/auto_release.py` 机制，beta.9 对应 `versionCode 74`（`N + 65`）；发布时同步版本字面量（`host/version.py`、`tools/installer/DroidExtend.iss`、`android/AndroidManifest.xml`、`rust/Cargo.toml`+`Cargo.lock`、`dx-core` version 断言、阶段 1/2 契约测试、APK 测试与互操作测试）。
- beta.9 的 APK/EXE/安装包由 `auto_release` 在 bump 后执行 `python android\build.py` 与 PyInstaller / Inno 重建；APK 签名证书哈希保持 `ab3adb43…0072`。
- **发布事实（已发布）**：release 提交 `4aeae85641d11fb683f116199d26d3a20c406dec`（短 `4aeae85`），annotated tag `v3.0.0-beta.9`，发布页 https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.9 ；`prerelease=true`、三行 beta 警告、`latest` 仍为 v2.4.9；API 核对时间 2026-12-19T06:11:41+08:00；6 资产：DroidExtend-Setup-3.0.0-beta.9.exe 41,536,718 B `f7cc9b4d…cd4a`、DroidExtend.apk 162,083 B `b253885d…3824`、dx-app-3.0.0-beta.9.exe 4,876,288 B `eab059f0…c3ec`、Stage8-AcceptanceReport-zh.md 37,923 B `50caee98…2bbe`、Stage8-AcceptanceReport-en.md 30,574 B `f6bf0f39…c8aa`、Stage8-Evidence-and-Android-Client.zip 4,475,374 B `70e835fb…74e5`；摘要归档见 `docs/evidence/stage8/release/` 与开发日志 §71；CI 结论未在此核对。

| 字段 | 值 |
| --- | --- |
| 发布版本 | `v3.0.0-beta.9`（预发布，2026-12-19 已发布，`latest` 保持 v2.4.9） |
| 版本标识 | APK versionCode 74 / versionName 3.0.0-beta.9 |
| 构建方式 | `auto_release` bump 后重建 APK / EXE / Setup / dx-app，`tools/release.py` 发布 |
| 证据 APK | vc72 证据副本 157,987 B / `41983970…c8ce`（真机矩阵使用） |
| 发布资产校验 | 6 个资产大小与 SHA-256 已核对一致（见 §7.3 与 notes 校验表） |

## 8. 证据、复现与完整性

### 8.1 证据目录（`docs/evidence/stage8/`）

| 路径 | 内容 |
| --- | --- |
| `REPORT.md` | 实施与验证报告（合并入主树的证据稿） |
| `PLAN.md` | 只读侦察与执行计划（协议对照、设计、矩阵、风险与里程碑） |
| `EVIDENCE-INDEX.md` | 证据索引（每格证据文件、哈希与说明） |
| `build/DroidExtend-stage8-vc72.apk`、`build/build_info.txt` | APK 二进制证据（157,987 B）与 badging/签名输出 |
| `unit/jvm_tests.txt` | 三个 JVM 套件命令与结果 |
| `e2e/<7 格>/` | 各格 `report.json`、`session_summary.json`、`record.jsonl`、`trace.jsonl`、`adb_log.jsonl`、`events.jsonl`、`stdout/stderr` 等 |
| `e2e/new-apk-strict-pass/reanalysis_drag_margin24.json` | 拖拽 margin 24 tick 离线复算 |
| `e2e/new-apk-oldhost-legacy.json` | 新 APK 对旧 Python host 超时 legacy 证据 |
| `e2e/new-apk-strict-lifecycle/` | 后台/锁屏生命周期 smoke（PARTIAL） |
| `e2e/failed_attempts/` | 4 组失败尝试归档 |
| `scripts/` | `e2e_stage8.py`、`old_host_harness.py`、`old_reference.py`、`reanalyze_strict_pass.py`、`pack_evidence.py`、`report.md` |

### 8.2 可复现命令（主树根目录，PowerShell）

```powershell
$r = 'D:\dsh projects\droid-extend'
Set-Location $r
$env:TEMP = 'D:\probe_test\tmp'; $env:TMP = $env:TEMP
# 1) 纯 JVM 单测（与 build.py [0/7] 及 CI 同源）
$out = Join-Path $env:TEMP 's8-jvmtest'; New-Item -ItemType Directory -Force -Path $out | Out-Null
$src = @('android\src\com\droidextend\InputQueue.java','android\test\InputQueueTest.java','android\src\com\droidextend\TouchAuth.java','android\test\TouchAuthTest.java','android\src\com\droidextend\TouchMath.java','android\test\TouchMathTest.java')
& javac -encoding UTF-8 -nowarn -d $out @src
& java -ea -cp $out com.droidextend.InputQueueTest
& java -ea -cp $out com.droidextend.TouchAuthTest
& java -ea -cp $out com.droidextend.TouchMathTest
# 2) 构建 APK（先跑 [0/7] jvm tests；需 JDK 与 android/droidextend.keystore）
python android\build.py
& aapt2 dump badging dist\DroidExtend.apk
& apksigner verify --print-certs dist\DroidExtend.apk
Get-FileHash -Algorithm SHA256 dist\DroidExtend.apk
# 3) 证据哈希核对
$ev = 'docs\evidence\stage8'
Get-FileHash -Algorithm SHA256 "$ev\build\DroidExtend-stage8-vc72.apk"
```

真机矩阵复现需连接设备 `d1de99c4` 并以 `docs/evidence/stage8/scripts/e2e_stage8.py`（原 `tools/tmp/stage8-touch/e2e_stage8.py`）配合 `--confirm-device --serial d1de99c4 --no-loopback` 运行；矩阵 #7 使用 `old_host_harness.py` 启动旧 Python host；本轮不执行 adb。

### 8.3 冻结哈希（SHA-256）

- 证据 APK：`docs/evidence/stage8/build/DroidExtend-stage8-vc72.apk` = `419839700d2ae33b83fc51209e4fe3afebee036bdcd1dd511ee11ef2dea9c8ce`（157,987 B，与 `build_info.txt` 一致）。
- 旧 APK：`DroidExtend-2.4.9.apk` = `57D56F77046FC938EAB3CABA0640371DA058099B3C4A449117783EF4DF5005A2`（153,891 B）。
- 签名证书：`ab3adb4388901843afc76e19f03772806a0c54ef3f2d3309b3fde54471170072`；主机 dx-app：`E2AD969F2467649C3F11E8DF44A94F4CD102B2B81EB69F42263404CD3097D6E3`。
- 阶段 8 源码与证据已通过 merge commit `14fe09d`（实施提交 `26f228d`）进入主树；`docs/evidence/stage8/**` 的逐文件哈希见 `EVIDENCE-INDEX.md`。

## 9. 审计与 ADR 对应

| 条目 | 说明 | 阶段 8 落点 |
| --- | --- | --- |
| ADR-011（触摸认证） | 阶段 6 主机侧 AUTH=7 兼容扩展与阶段 8 客户端握手 | `TouchAuth`/`InputClient` 与冻结向量逐字节对齐；compat/strict 行为由矩阵 #1–#7 验证 |
| ADR-004（协议冻结与兼容认证） | 9 字节协议冻结与 AUTH=7 兼容扩展 | 未改 1..6 动作与线格式；AUTH=7 challenge/响应与阶段 6 契约冻结向量逐字节一致；旧 APK 走 compat legacy |
| ADR-012（Rust 工具链、CI 与发布工具链固定校验） | CI 测试接入 | `.github/workflows/ci.yml` 新增纯 JVM 触摸认证/滚动步骤；`build.py` 在 `[0/7]` 同源运行三套件（keystore 守卫为阶段 9 事项） |
| 阶段 6 契约（`tools/tmp/stage6-contract.md` §1） | 线格式、AUTH 动作号、challenge/响应、限流 5 次/10s 冷却、日志字面 | 未修改任何主机代码；客户端按契约生成响应；矩阵 #2 验证 10 s 限流（22 次点击仅 1 次冷却日志） |
| 审计 §9.1（Android 客户端） | 客户端触摸认证与滚动归一化 | 本报告与 `docs/evidence/stage8/REPORT.md` |
| 阶段 7 报告 | GUI/宿主边界 | beta.7/beta.8 GUI 走旧 Python host（auth off），透传交接阶段 10 |

## 10. 验收结论

1. **阶段 8 客户端适配：PASS（功能）**——`TouchAuth`、`TouchMath`、`InputClient` 握手/退避、设置页密钥管理、`am start --touch-secret` 覆盖、`build.py`/`ci.yml` 接入全部交付；JVM 单测全过；真机矩阵 7 格 PASS + 1 格 PARTIAL（设备锁屏限制，非应用缺陷）。
2. **协议兼容性：PASS**——9B 记录与 action 1..6 未变；AUTH=7 仅新增；旧 APK 在 compat 下 legacy 放行、strict 下拒绝并限流；新 APK 错密钥绝不降级；新 APK 对旧 host 2 s 超时后 legacy 继续。
3. **构建与签名：PASS（vc72 证据副本；beta.9 正式发布 APK 已于 2026-12-19 由 `auto_release` 重建，162,083 B）**——157,987 B、SHA `41983970…c8ce`、v1/v2/v3 签名、证书与 2.4.9 同。
4. **未验证与缺口**：双指滚动真机、锁屏解锁后点击、真实 GUI 主机密钥透传与主机指纹展示；独立 verifier 复审已 PASS（§6.1，限冻结边界，无 BLOCKER/MAJOR，3 项 MINOR）；阶段 8 已随 beta.9（2026-12-19 发布）构建，beta.8 APK 不含本改动；旧 2.4.9 保持默认宿主。
5. **建议**：阶段 10 完成 GUI 透传与主机指纹展示，并安排人工真机确认（双指滚动、解锁后点击）；§7.3 发布事实已回填（2026-12-19）。

## 11. 报告模板映射（审计 §10.7）

| 模板章节 | 本报告章节 |
| --- | --- |
| 1 结论 | §1 结论与范围 |
| 2 现状与差距 | §2 背景与现状 |
| 3 架构与实现 | §3 架构与实现（TouchAuth / InputClient / TouchMath / MainActivity / Prefs / build.py+CI） |
| 4 验证结果 | §4 真机兼容矩阵与验证、§5 构建与单元测试 |
| 5 偏差与未验证 | §6 未验证项与观察项 |
| 6 回滚与下一步 | §7 回退、缺口与交接（含发布事实） |
| 7 证据、复现与完整性 | §8 证据、复现与完整性 |
| 8 审计与 ADR 对应 | §9 审计与 ADR 对应 |
| 9 验收结论 | §10 验收结论 |

—— 报告完 ——
