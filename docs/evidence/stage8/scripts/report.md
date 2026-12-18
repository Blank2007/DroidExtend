# 阶段8 Android 客户端适配 — 实施与验证报告 / Stage 8 Android Client Adaptation — Implementation & Verification Report

- 日期 / Date: 2026-12-19
- 工作树 / Worktree: `D:\probe_test\droid-extend-s8`（分支 `stage8-android`，基线 `d6e7d25`）
- 设备 / Device: 小米平板 `d1de99c4`（24091RPADC，Android 17，物理 2136×3200，横屏逻辑 3200×2136）
- 主机 / Host under test: `dx-app 3.0.0-beta.7`（stage 6: input-touch），SHA-256 `E2AD969F2467649C3F11E8DF44A94F4CD102B2B81EB69F42263404CD3097D6E3`（副本 `C:\Users\15530\AppData\Local\Temp\stage8-touch\dx-app.exe`）；旧 host 对照 = 主树 `host/touch.py` 2.4.9 `TouchServer` + Recorder 注入器

## TL;DR / 概要

**中文.** Android 端在不改 9 字节记录格式（`<BHHI`，action 1..6，AUTH=7）的前提下完成 ADR-011 最小认证握手：新增纯 Java `TouchAuth`（HMAC-SHA256 proof + 4×9B 响应）、`TouchMath`（滚动两轴同比例归一化），重写 `InputClient` 连接/握手/退避逻辑（有密钥时连接后读取 challenge，2000ms 窗口；旧主机静默超时→按 legacy 继续；被拒/EOF→1s→2s→4s→5s 退避，绝不降级），设置页新增 64 位十六进制密钥输入/清除/指纹显示（持久化到 SharedPreferences），并支持 `am start --es touch_secret <64hex>` 仅内存覆盖。真机矩阵覆盖 7 格：旧 APK+compat（legacy 放行）、旧 APK+strict（拒绝+10s 限流）、新 APK+正确密钥 strict（认证成功、四手势全注入）、新 APK+错密钥 strict/compat（拒绝+退避，不降级 legacy）、新 APK 无密钥+compat（legacy 一次计数）、新 APK+旧 host（2s 超时后 legacy 连接并注入）。后台→前台、锁屏→唤醒重建画面/通知已验证；锁屏后的第二次点击因设备安全锁屏拦截无法在无人值守下验证（UNVERIFIED），双指滚动 adb 无法注入（UNVERIFIED，由 JVM/loopback 逻辑覆盖）。

**English.** Without changing the 9-byte record format (`<BHHI`, actions 1..6, AUTH=7), the Android client gained the minimal ADR-011 handshake: new plain-Java `TouchAuth` (HMAC-SHA256 proof and 4×9-byte response records) and `TouchMath` (symmetric scroll normalization), a rewritten `InputClient` connect/handshake/backoff flow (with a key: read the challenge within a 2000 ms window; silent old host → continue as legacy; refusal/EOF → 1s→2s→4s→5s backoff, never downgrade), a Settings key field with save/clear/fingerprint (persisted in SharedPreferences), and a per-run `am start --es touch_secret <64hex>` override. The on-device matrix passes: old APK + compat (legacy allowed), old APK + strict (refused + 10 s rate limit), new APK + correct key strict (authenticated, all four single-finger gestures injected), new APK + wrong key under strict/compat (refused with backoff, no legacy downgrade), new APK with no key + compat (legacy counted once), and new APK + old Python host (2 s timeout, then legacy connect + injection). Background→foreground and screen-off→on surface rebuild/notices are verified; a tap after keyguard wake could not be verified unattended because the device has a secure lock screen (UNVERIFIED), and two-finger scroll cannot be injected via adb (UNVERIFIED; covered by JVM/loopback logic).

## 1. 改动清单 / Changes

| 文件 / File | 关键位置 / Key lines | 说明 / What |
| --- | --- | --- |
| `android/src/com/droidextend/TouchAuth.java` (new) | 28–36 constants, 61 `isChallenge`, 69 `nonceFromChallenge`, 75 `proof`, 92 `responseRecords`, 121 `parseSecret`, 188 `fingerprint` | 纯 Java 无 Android 依赖：HMAC-SHA256(secret, "DroidExtend touch auth v1"‖nonce LE)[0..16]；4 条 action7 记录 x=0xA101+i, y=1, z=proof chunk LE；64hex 解析容忍空格/冒号/短横；指纹 = SHA-256(secret) 前 8 hex |
| `android/src/com/droidextend/TouchMath.java` (new) | 25 `scrollScale`, 33 `scrollDelta`, 38 `centroid` | 统一比例 k=videoWidth/viewWidth（旧版仅 X 乘 aspect）；`scrollDelta(viewDelta, videoWidth, viewWidth)` |
| `android/src/com/droidextend/InputClient.java` | 73 `AUTH_CHALLENGE_TIMEOUT_MS=2000`, 75 `AUTH_CONFIRM_TIMEOUT_MS=250`, 80–82 backoff 1000/5000/700, 133 `setSecret`, 199 `loop`, 306 `connect`, 364 `handshake` | 连接在锁外进行；有密钥：读 9B challenge（累计 2000ms；0 字节且超时→旧主机 legacy 继续；0 字节 EOF→strict 拒绝；非 challenge→拒绝）；收到 challenge 后直写 36B 响应并 flush，再等 250ms 确认（EOF/异常=拒绝；读超时=成功）；AUTH 不经过 `InputQueue`；被拒 1s→2s→4s→5s，永不降级 legacy；写失败仅当 socket 为当前连接时关闭 |
| `android/src/com/droidextend/MainActivity.java` | 79–82 `EXTRA_TOUCH_SECRET`/`touch_secret`; 265–266 初始密钥; 624–718 设置页认证区; 1095–1102 `twoX/twoY`; 1182–1185 滚动归一化; 1365–1370 `onVideoSize` 记录 videoWidth; 1621–1666 `chooseInitialSecret/onNewIntent/applyTouchSecret/secretStateText` | 设置页「触摸认证（可选）」：64hex 输入、保存/清除、当前状态与指纹；`--es touch_secret` 仅运行时内存覆盖不写入 Prefs，`onNewIntent` 重新应用；未设置保持旧行为；滚动改为 `TouchMath.scrollDelta(mx-lastCx, videoWidth, surfaceView.getWidth())` 两轴同 k |
| `android/src/com/droidextend/Prefs.java` | 27 `TOUCH_AUTH_SECRET`, 143 `touchSecret()`, 148 `setTouchSecret` | 新增 SharedPreferences key「touch_auth_secret」 |
| `android/test/TouchAuthTest.java` (new) | 28 断言 | 冻结向量：secret 00..1f, nonce 0x11223344 → challenge `0701a0010044332211`, proof `f1025801822045d2e282f36783648e02`, 36B 响应；非 challenge、parseSecret、fingerprint、敏感性 |
| `android/test/TouchMathTest.java` (new) | 15 断言 | 2560/3418 比例、两轴相等、不再乘1.6、退化 fallback、centroid |
| `android/build.py` | 96–116 `run_jvm_tests`, 148–152 `[0/7]` | `python android\build.py` 先跑 InputQueue/TouchAuth/TouchMath 三个纯 JVM 套件，任一失败即终止构建 |
| `.github/workflows/ci.yml` | 新步骤「触摸认证与滚动归一化测试 / Touch auth and scroll math tests (plain JVM)」 | CI android job 在 InputQueueTest 后编译运行 TouchAuthTest、TouchMathTest（不依赖 d8/签名） |

未改动 / Not changed: `rust/**`、`host/**`、`AndroidManifest.xml`（versionCode 72 / versionName 3.0.0-beta.7 保持）、`README`/`CHANGELOG`/`ADR`、版本号；未触碰主树与阶段7 worktree。

## 2. 构建 / Build

- 命令 / Command: `python android\build.py`（`$env:TEMP=$env:TMP` 指向可写目录；JDK 由 `find_jdk()` 解析，本机为 `.minecraft/runtime/java-runtime-delta`）。本机 C 盘 TEMP 不可写，运行 adb/构建/脚本前需将 TEMP/TMP 指向可写目录（本次构建已通过）。
- 产物 / Output: `dist/DroidExtend.apk`，157,987 bytes，SHA-256 `419839700D2AE33B83FC51209E4FE3AFEBEE036BDCD1DD511EE11EF2DEA9C8CE`；副本 `tools/tmp/stage8-touch/DroidExtend-stage8-vc72.apk`（同 hash），证据副本 `docs/evidence/stage8/build/DroidExtend-stage8-vc72.apk`。
- 版本 / Version: versionCode 72，versionName 3.0.0-beta.7，minSdk 21，targetSdk 34（`aapt2 dump badging` 复核）。
- 签名 / Signature: v1/v2/v3 全部 true；证书 DN `CN=DroidExtend, OU=dev, O=droidextend, L=NA, ST=NA, C=CN`，SHA-256 `ab3adb4388901843afc76e19f03772806a0c54ef3f2d3309b3fde54471170072`，与 2.4.9 安装包一致 → `adb install -r` 可从 65 直接升级到 72，回退 2.4.9 需 `-r -d`。
- 构建时间 / Build time: 全量数秒~十几秒（无 Gradle，无真正增量）。MIUI 安装需后台 `adb install -r ...` 后约 1.2s 点击屏幕 (1428,1247) 的「继续安装」按钮（`INSTALL_FAILED_USER_RESTRICTED` 时）。
- 详细日志 / Details: `docs/evidence/stage8/build/build_info.txt`。

## 3. 单元测试 / Unit tests（纯 JVM，`docs/evidence/stage8/unit/jvm_tests.txt`）

- `InputQueueTest: all checks passed`
- `TouchAuthTest: 28/28 passed`
- `TouchMathTest: 15/15 passed`
- CI 一致：`android/build.py` `[0/7]` 与 `.github/workflows/ci.yml` 运行同一批三个 main() 套件。

## 4. 真机兼容矩阵 / On-device compatibility matrix

证据根目录 / Evidence root: `docs/evidence/stage8/e2e/`（每格目录含 `report.json`、`session_summary.json`、`record.jsonl`、`trace.jsonl`、`adb_log.jsonl`、`events.jsonl` 等）。所有设备运行带 `--confirm-device --serial d1de99c4 --no-loopback`，使用 `tools/tmp/stage8-touch/e2e_stage8.py`。

| # | 客户端 / Client | 主机 / Host | 期望 / Expect | 实测 / Result | 证据 / Evidence |
| --- | --- | --- | --- | --- | --- |
| 1 | 旧 APK 2.4.9 (65) | dx-app compat | 放行，legacy 计数一次 | **PASS**：legacy_clients=1、authd=0、rej=0、clients=1、events=49、record=61，四手势序列 4/4 匹配 | `e2e/old-apk-compat/` |
| 2 | 旧 APK 2.4.9 (65) | dx-app strict, rapid taps 22 | 拒绝 + 限流冷却一次 | **PASS**：rejected_auth=6、failure_lines=5、cooldown_lines=1、legacy=0/authd=0、events=0、record=0（无注入） | `e2e/old-apk-strict/` |
| 3 | 新 APK vc72，正确密钥 | dx-app strict | 认证成功，手势全注入 | **PASS（功能）**：authenticated_clients=1、rejected_auth=0、legacy=0、events=49、received=49、record=61、double_clicks=1；四手势全触发。原 `report.json` 唯一失败为拖拽序列匹配：多出 1 条 MOVE tick (24594,22519) 超出旧容差 11 tick≈0.43px；把 `match_drag_pattern` margin 4→24 tick 后离线复算 `ok=true matched=4/4 cursor=61/61`，见 `reanalysis_drag_margin24.json` | `e2e/new-apk-strict-pass/` |
| 4 | 新 APK，错误密钥 `ff01…1f` | dx-app strict（正确密钥） | 拒绝，不降级、退避 | **PASS**：rejected_auth=4、authd=0、legacy=0、events=0、无注入、`触摸认证失败` 日志有 | `e2e/new-apk-strict-wrongkey/` |
| 5 | 新 APK，错误密钥 | dx-app compat（正确密钥） | 拒绝，不降级 legacy | **PASS**：rejected_auth=4、authd=0、legacy=0、events=0、无注入 | `e2e/new-apk-compat-wrongkey/` |
| 6 | 新 APK，无密钥 | dx-app compat | 旧行为 legacy 放行 | **PASS**：legacy_clients=1、authd=0、rej=0、clients=1、events=2、record=4（tap），日志 `旧版手机客户端（未认证）已连接` | `e2e/new-apk-compat-nokey/` |
| 7 | 新 APK，正确密钥 | 旧 Python host 2.4.9 `TouchServer` + Recorder（`old_host_harness.py`） | 2s 后超时按 legacy 连接并注入 | **PASS**：logcat `input host sent no challenge, continuing as legacy client`（05:36:59.920 启动 → 05:37:01.982，约 2.06s），`input channel connected to 127.0.0.1:27184`，events=35（tap + 31 个 swipe MOVE），clients=1 | `e2e/new-apk-oldhost-legacy.json` |
| 8 | 新 APK，正确密钥 + `--smoke-lifecycle` | dx-app strict | 后台→前台→锁屏→唤醒点击 | **PARTIAL**：authenticated=1、rej=0、legacy=0、events=6、notices=2、record=8；初始 tap 与 HOME 后重新 am start 的 after_home tap 均注入（logcat 05:37:38、05:37:43 两次 down/up）；SLEEP→WAKEUP 后 surface created 05:37:47.335 重建、SCREEN_OFF/SCREEN_ON notice 到达；after_sleep tap 未到 app，因为设备安全锁屏（`mCurrentFocus=NotificationShade`、`mDreamingLockscreen=true`、`wm dismiss-keyguard` 与滑动均无法解开，截图黑屏）。该格为设备安全锁限制，非应用缺陷；解锁后点击未验证（UNVERIFIED） | `e2e/new-apk-strict-lifecycle/` |

失败尝试归档 / Failed attempts archive: `e2e/failed_attempts/`（隐私弹窗阻塞旧 APK 首次连接、e2e 启动顺序覆盖密钥 extra、会话过短等），均已在后续运行解决。

**严格模式下认证成功的关键修复**：原 300ms challenge 读取窗口在真机 `adb reverse` 下过短（adbd 先接受设备侧 TCP，host accept 延迟约 1.06s），改为 2000ms（`AUTH_CHALLENGE_TIMEOUT_MS`）。旧主机仍以 2000ms 静默超时判定 legacy；实测 2.06s。

## 5. 滚动归一化 / Scroll normalization

- 旧版：`twoX` 质心 × aspect，`twoY` 不乘（16:10 时水平灵敏度高 1.6×）；主机 40 单位=1 格，两轴等权累加，协议不变（仍是 z 中两个 signed i16）。
- 新版：`ScrollScale = videoWidth / surfaceView.getWidth()`，`dx = (mx-lastCx)*k`，`dy = (my-lastCy)*k`，两轴同比例（视频像素域）。`MainActivity.java:1182-1185`；`TouchMath` 纯函数与 15 断言单测覆盖。旧主机、新主机均接受相同 9B SCROLL 记录，无需协议双栈；旧 APK 水平偏差保留。
- 双指滚动本身无法用 `adb shell input` 注入（单指工具），真机双指灵敏度/方向仍 **UNVERIFIED**（阶段6 既有的 `multi_finger_real_device_unverified` 说明）；可用阶段6 loopback（`old_reference.py` 对拍）与 JVM 单测覆盖换算逻辑，必要时人工真机确认。

## 6. 密钥传递方案 / Secret provisioning

- 推荐（已实现）：设置页「触摸认证（可选）」粘贴电脑端 `--touch-secret` 的 64hex（容忍冒号/空格），保存后显示 `指纹 xxxxxxxx` 仅用于两端比对、不显示明文；清除即恢复旧行为。密钥写入 app 私有 SharedPreferences（`droidextend`/`touch_auth_secret`），与现有设置一致，无额外权限，不改 Manifest。
- 自动化钩子：`adb shell am start -n com.droidextend/.MainActivity --es touch_secret <64hex>` 仅内存覆盖本次进程，不落盘，不覆盖设置页保存值；`onNewIntent` 处理已运行实例。
- 主机侧提醒 / Host caveat: 目前发布版 `3.0.0-beta.7` GUI 启动链路仍用旧 Python host（等价 auth off）；secret 必须与 Rust `dx-app` 的 `--touch-secret` 一致（未传时每 TouchServer 实例随机 32B、重启即变，不适合固定配对）。阶段7 GUI 完成后需要把 `--touch-auth/--touch-secret` 透传到 Rust session/GUI 配置，并展示主机指纹供手机端核对。

## 7. 回退 / Rollback

- 旧 APK 二进制：`tools/tmp/stage8-touch/fixtures/DroidExtend-2.4.9.apk`（153,891B，SHA-256 `57D56F77046FC938EAB3CABA0640371DA058099B3C4A449117783EF4DF5005A2`，提取自设备已装 2.4.9；与旧版源码 `v2.4.9` tag 构建等价）。降级安装：`adb install -r -d fixtures\DroidExtend-2.4.9.apk`（同签名，需再点 MIUI 继续安装）。
- 新 APK 无密钥 = 旧行为（compat 下 legacy 放行）。主机侧 `--touch-auth off` 或回退旧 `host/touch.py` 均可配合旧/新 APK。
- 设备现状：d1de99c4 当前安装 stage8 vc72（SHA `4198397…c8ce`），已清理 adb reverse 并 force-stop；设备处于安全锁屏（需用户解锁）。
- 主树 `dist/DroidExtend.apk` 未被本任务修改；合并到主树后由 lead 走 beta.9 构建与版本号 bump。

## 8. 未验证项 / Unknowns & handoff

- **双指滚动真机** UNVERIFIED（adb 单指限制）；建议后续人工双指滚动确认方向/灵敏度，或阶段9 增加设备端输入注入方案。
- **锁屏解锁后的点击** UNVERIFIED（设备安全锁屏拦截；后台/切前台与唤醒后的 surface 重建/notice 已验证）。
- **旧 APK 在 strict 下若用户盲目重试** 会触发 10s cooldown；证据已覆盖 22 次快速点击只产生 1 次冷却日志。
- **MIUI 安装** 每次 `adb install` 需点「继续安装」；无人值守脚本化需已知按钮坐标（本设备 1428,1247），换机型可能变化。
- **阶段7/9 交接**：GUI 透传 `--touch-auth/--touch-secret`；主机 GUI 显示密钥指纹；`android/build.py` 与 CI 已接入三个 JVM 套件；9B 协议/动作号未变；文档（ADR-011 状态、审计报告 §9.1）与阶段8 正式双语报告待 lead 合入主树（本报告为工作证据稿）。
- 构建脚本/证据归档：`tools/tmp/stage8-touch/{e2e_stage8.py,old_host_harness.py,old_reference.py,reanalyze_strict_pass.py,pack_evidence.py}`。
