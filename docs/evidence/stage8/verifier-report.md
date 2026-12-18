# 阶段 8 独立验证报告 — Android 触摸认证与滚动归一化

> 验证者：stage6-verifier（独立于阶段 8 实现者）；验证时间：2026-12-19 05:52–06:05 +08:00。
> 结论：**PASS（仅限阶段 8 冻结边界）**——客户端源码、JVM 单测复跑、证据链与验收文档事实核查均通过；**无 BLOCKER、无 MAJOR**。存在 3 项 MINOR（证据可复现性）与若干 OBS/GAP/UNVERIFIED，均不阻塞阶段 8 验收。
> 基线：主树 `D:\dsh projects\droid-extend`，分支 `rust-rewrite`，merge commit `14fe09d`（来自 lead 与验收文档；本机 PATH 无 git，未独立执行 git 命令核对）。

## 1. 验证对象与边界

| 对象 | 记录 |
|---|---|
| 阶段 8 范围 | Android 客户端触摸认证（AUTH=7，HMAC-SHA256 proof + 4×9B 响应）、challenge 读取超时、错误密钥不降级、退避、滚动归一化 `k = videoWidth / viewWidth`、设置页密钥/Prefs/`am start --es touch_secret`、构建与 CI 的 JVM 测试接入 |
| 验收文档 | `docs/阶段8-Android客户端适配.md`（37,574 B，SHA-256 `F09D190E3EC9D068C6B9652D2CE5F9D36D02B64B378837F4EE70EC512D3E3AE9`，mtime 05:55:25）；`docs/STAGE8_ANDROID_CLIENT_AUTH.en.md`（30,106 B，SHA-256 `F370D89C4927026490C29AE8DCC9F5DA18DEC484DE490FEDAF8D5F6E8E934588`，mtime 05:55:30） |
| 未改动的边界 | 9B 记录线格式 `<BHHI` 与 action 1..6 不变（AUTH=7 仅新增）；未改 AndroidManifest/资源/签名密钥；未发布 beta.9 |
| 已发布 beta.8 边界 | beta.8 APK 153,891 B / vc73 不含阶段 8 改动；阶段 8 随 beta.9（versionCode 74）构建。验证期间（05:52:59）主树 `dist/DroidExtend.apk` 已变为 162,083 B、SHA-256 `5A73C954037E8C33F44B547B4A77A076E015596249119A36AD38A7B361DE458C`，dex 内已含 `TouchAuth`/`TouchMath` 类与 `touch_secret`/`touch_auth_secret` 常量（应为合并后的 beta.9 预构建）；该产物不在阶段 8 本轮证据范围（见 UNVERIFIED） |

### 1.1 源码哈希（验证时点，mtime 均为 2026-12-19 05:51:52，合并后未变）

| 文件 | 字节 | SHA-256 |
|---|---:|---|
| `android/src/com/droidextend/TouchAuth.java` | 7,219 | `E9B2484C761FDB43BCCAA8F9A4B7077CF8176DEDB0EB4D77ECF278C71E85541B` |
| `android/src/com/droidextend/TouchMath.java` | 1,625 | `0681AF8887B58F757EE1EA28CC62FD2CDDA94A25563A4BBF030E5D6B0ACFE359` |
| `android/src/com/droidextend/InputClient.java` | 19,184 | `48742F78738868BC6682A0858D1A34C4F8752E14D49BEEBCB3DB9E0CEF424CEB` |
| `android/src/com/droidextend/MainActivity.java` | 72,142 | `6CC50E2C2945E8B89E976F4894C22CB3AF51147BFB55257781250951FC5979A7` |
| `android/src/com/droidextend/Prefs.java` | 5,450 | `A04AD9D2050425867EF55618555C46567D0F6698250BAC68AEE935DD3EA31F5D` |
| `android/test/TouchAuthTest.java` | 5,756 | `D51B1FAF832289915EEBE55563AC932254851AC8F35B787C6BAAC2C5D90FB8DF` |
| `android/test/TouchMathTest.java` | 2,718 | `951098A90464A38AD80B3B589B5CEF7ED370A680510AF78595F429DED331ECBB` |
| `android/test/InputQueueTest.java` | 8,573 | `DE656166690AEF9D06126B944BE1E92CAE4A00A7107B7288F2AD8932A3D2F960`（mtime 2026-11-29，既有文件） |
| `android/build.py` | 11,719 | `98021732C0092B36122A8133AE66E019697CCF64E03190AAC86E1C5C1060FD61` |
| `.github/workflows/ci.yml` | 12,780 | `088074C3EA7060BD9E457215C9C717D25ACDE6F765D409BCB9F1F32CE46EE795` |

## 2. 环境与方法

- 环境：Windows 沙箱，PATH 无 `java`/`javac`，`JAVA_HOME` 为空；使用可用 JDK **Temurin 21.0.12.1+1**（`D:\dsh projects\FAFUer-Campus\.toolchain\jdk\jdk-21.0.12.1+1`）。
- 沙箱限制：`javac`/`java` 子进程不能写入 `D:\probe_test\stage8-verify` 或 `C:\Temp`；因此编译产物放 `D:\dsh projects\droid-extend\android\build\jvmtest-verify`（临时未跟踪目录，不触碰 `dist`），运行日志写 `D:\probe_test\stage8-verify\`。
- 未执行 `python android\build.py` 全量构建（会重写 `dist/DroidExtend.apk` 并需要完整 Android SDK/签名环境）；改为静态审阅 `build.py`/CI 钩子 + 直接 `javac`/`java` 复跑三个 JVM 套件。
- 方法：源码逐行核对 + 独立复跑 JVM 测试 + 逐格审阅 `docs/evidence/stage8/**` 的 report/record/events/session_summary/adb_log/logcat 与脚本溯源 + 中英文验收文档事实核对。

### 2.1 JVM 单测独立复跑（非引用他人日志）

```powershell
$jdk='D:\dsh projects\FAFUer-Campus\.toolchain\jdk\jdk-21.0.12.1+1\bin'
$out='D:\dsh projects\droid-extend\android\build\jvmtest-verify'
$src=@('android\src\com\droidextend\InputQueue.java','android\test\InputQueueTest.java',
       'android\src\com\droidextend\TouchAuth.java','android\test\TouchAuthTest.java',
       'android\src\com\droidextend\TouchMath.java','android\test\TouchMathTest.java')
& "$jdk\javac.exe" -encoding UTF-8 -nowarn -d $out $src   # exit 0
& "$jdk\java.exe" -ea -cp $out com.droidextend.InputQueueTest  # InputQueueTest: all checks passed (exit 0)
& "$jdk\java.exe" -ea -cp $out com.droidextend.TouchAuthTest   # TouchAuthTest: 28/28 passed (exit 0)
& "$jdk\java.exe" -ea -cp $out com.droidextend.TouchMathTest   # TouchMathTest: 15/15 passed (exit 0)
```

| 套件 | 独立输出 | 退出码 | 与证据 `unit/jvm_tests.txt` 一致 |
|---|---|---:|---|
| InputQueueTest | `InputQueueTest: all checks passed` | 0 | 是 |
| TouchAuthTest | `TouchAuthTest: 28/28 passed` | 0 | 是（证据 280 B，SHA-256 `5456766EB295658BE6F5807ECD6B72E5F352065056B8FE6C08DC886218699452`） |
| TouchMathTest | `TouchMathTest: 15/15 passed` | 0 | 是 |

日志副本：`D:\probe_test\stage8-verify\{jvm_compile.log,InputQueueTest.log,TouchAuthTest.log,TouchMathTest.log}`。

## 3. 源码正确性审查（独立对照阶段 6 协议与阶段 8 计划）

### 3.1 `TouchAuth.java`
- 常量与阶段 6 主机 `dx-input/src/auth.rs` 完全对齐：`AUTH_ACTION=7`、`CHALLENGE_X=0xA001`、`RESPONSE_X_BASE=0xA101`、`AUTH_VERSION=1`、`PROOF_LEN=16`、`RESPONSE_RECORDS=4`、`RECORD_SIZE=9`、`SECRET_LEN=32`、`RESPONSE_BYTES=36`；前缀 `DroidExtend touch auth v1`（US_ASCII）。
- `proof = HMAC-SHA256(secret, prefix || nonce_le)[0..16]`（`javax.crypto.Mac HmacSHA256`）；与阶段 6 主机 `proof(secret, nonce)` 一致。冻结向量：challenge `0701a0010044332211`、proof `f1025801822045d2e282f36783648e02`、响应 `0701a10100f1025801 / 0702a10100822045d2 / 0703a10100e282f367 / 0704a1010083648e02`（主机侧 `auth.rs` 测试断言同字节）；`TouchAuthTest` 28/28 断言通过（独立复跑）。
- `nonceFromChallenge` 取 offset+5..+8（4 字节小端 nonce），`responseRecords` 每条 9B `[action=7, u16 x=0xA101+i, u16 y=1, proof[4i..4i+4]]`，与协议冻结/旧 Python 一致。
- `parseSecret`：剔除空白、`:`、`-` 后必须恰好 64 个十六进制字符 → 32 B，否则返回 null；`formatSecret` 小写 hex；`fingerprint` = SHA-256(secret) hex 前 8 位；`hmacSha256` 标准实现。
- 观察（OBS-1）：`isChallenge(buf,off)` 只校验 `action==7 && u16(off+1)==0xA001`，未校验 `y/version==1`；与主机 `parse_response`（校验 y==1）相比更宽松，但不影响 proof 计算与拒绝语义（非 challenge 会返回 false），仅防御面观察。

### 3.2 `TouchMath.java`
- `scrollScale(videoWidth, viewWidth)`：任一 <=0 回落 1f，否则 `videoWidth / (float) viewWidth`；`scrollDelta = viewDelta * scale`；`centroid=(a+b)*0.5f`。两轴共用同一 `k = videoWidth/viewWidth`，修复旧版 X 只乘 aspect（1.6×）的偏差。`TouchMathTest` 15/15 断言通过（独立复跑）。
- `MainActivity.java:1178-1190` 滚动：`scaleW=videoWidth`、`viewW=surfaceView.getWidth()`，`dx=TouchMath.scrollDelta(mx-lastCx, scaleW, viewW)`、`dy=TouchMath.scrollDelta(my-lastCy, scaleW, viewW)`，阈值 `|dx|>0.5 || |dy|>0.5` 才 `input.scroll(dx,dy)`；`onVideoSize`（:1365-1370）在 UI 线程更新 `videoWidth` 并 `surfaceView.setAspect(w/(float)h)`。长按右键/双击/手势判定语义未改。

### 3.3 `InputClient.java` 握手与退避状态机
- 常量：`AUTH_CHALLENGE_TIMEOUT_MS = 2000`、`AUTH_CONFIRM_TIMEOUT_MS = 250`、`BACKOFF_FIRST_MS = 1000`、`BACKOFF_MAX_MS = 5000`、`REFUSED_RETRY_MS = 700`、`MOVE_INTERVAL_MS = 16`。
- 有密钥连接：累计 2000 ms deadline 读取 9B challenge；读到 0 字节且 EOF → 拒绝（strict 拒绝/冷却）；0 字节且超时 → `Log.i(input host sent no challenge, continuing as legacy client)` 并按 legacy 继续（兼容旧 host）；读满但非 challenge/EOF → 拒绝；成功则同步直写 36 B 响应 + flush（不经 `InputQueue`，避免与触摸记录乱序），随后 250 ms 读确认：EOF/异常 → `input auth rejected by host` 拒绝，读到任意字节 → `input unexpected post-auth byte from host` 拒绝，`SocketTimeoutException` 视为认证成功（`Log.i(input auth accepted)`）。
- **错误密钥永不降级**：`connect()` 中 secret 非空 → `handshake` 返回 false 即 `attempt.rejected=true` 关闭返回；catch IOException 若 `tcpConnected && key != null` 也标 rejected（不重置退避）。对应证据格 #4/#5 均为 `rejected_auth=4, authd=0, legacy=0, events=0, record=0`。
- 退避：rejected → `backoffMs = 0 ? 1000 : min(backoffMs*2, 5000)`，`retryAt=now+backoff`，`Log.w(input auth rejected, retrying in N ms)`；其它连接失败 → 700 ms 重试；`setSecret` 同值直接返回不扰动连接，变化则重置 backoff 并 `closeQuietly()`+`notifyAll()` 触发重握。写失败只在 `socket==current` 时清理，避免旧连接误关新连接（与阶段 6 主机“旧连接 EOF 不释放新连接”语义匹配）。
- 观察（OBS-2）：类顶注释仍写 “waits up to 300 ms”，与常量 2000 ms 不一致（陈旧注释，无功能影响）。
- 观察（OBS-3）：2000 ms 窗口与旧主机实测 2.06 s 接近；若主机 accept/发 challenge 超过 2 s，带密钥客户端会先判 legacy，strict 主机会按未认证记录拒绝（不泄数据、触发退避），可能出现重连循环——验收文档 OBS-3 已如实记录，建议阶段 7/10 透传时复核。

### 3.4 `MainActivity.java` / `Prefs.java` / 密钥传递
- 启动：`input = new InputClient(127.0.0.1, 27184)`；`touchSecret = chooseInitialSecret()`（:1622-1632）：intent 带 `touch_secret`（`EXTRA_TOUCH_SECRET`）则 `TouchAuth.parseSecret` 后 canonical（非法→null），否则 `TouchAuth.parseSecret(prefs.touchSecret())`；随后 `input.setSecret(touchSecret)`。
- `onNewIntent`（:1634-1642）更新 intent 并对 extra 调 `applyTouchSecret`（内存覆盖，不写 Prefs）；`applyTouchSecret`（:1645-1656）设置 `touchSecret`、`input.setSecret`、AppLog `auth  触摸认证密钥已设置/清除 fp=...` 并刷新设置页状态。
- 设置页认证区（:624-718）：状态文案（未设置 / 已设置·指纹 8 hex）、`EditText`（singleLine、`VISIBLE_PASSWORD`、monospace）、保存按钮：`parseSecret` 失败 Toast `密钥格式错误：需要 64 位十六进制字符`，成功 `prefs.setTouchSecret(canonical)` + `applyTouchSecret` + `密钥已保存`；清除按钮：`prefs.setTouchSecret("")` + `applyTouchSecret(null)` + `密钥已清除，恢复旧版兼容行为`。
- `Prefs.java`：`TOUCH_AUTH_SECRET = touch_auth_secret`，`touchSecret()` 返回 `sp.getString(key, "")`（null→""），`setTouchSecret` `apply()` 写值（空串清除）；文件 `droidextend`、`MODE_PRIVATE`。
- 构建/CI 钩子已核对：`android/build.py:96` `run_jvm_tests` 编译运行 InputQueueTest/TouchAuthTest/TouchMathTest（:104-106），`:151-152` 在 `[0/7] jvm tests` 调用；`.github/workflows/ci.yml:195-207` 编译并 `java -ea` 运行 TouchAuthTest/TouchMathTest，失败即抛错。

## 4. 证据审查（`docs/evidence/stage8/**`）

### 4.1 证据清单与哈希
| 文件 | 大小 | SHA-256 |
|---|---:|---|
| `REPORT.md` | 15,861 B | `C48890472D7ACC56476D0C0635F749DFDC2298D87656DE7A6812D3DD8E9CB413` |
| `EVIDENCE-INDEX.md` | 25,111 B | `D96AF01755CFBA1696BADBA9853954B5DCB43DAE4F580D722964794E9E498D51`（05:57:56 重新生成；覆盖其余 135 files / 8,810,858 bytes） |
| `build/DroidExtend-stage8-vc72.apk` | 157,987 B | `419839700D2AE33B83FC51209E4FE3AFEBEE036BDCD1DD511EE11EF2DEA9C8CE`（与 REPORT §2 一致） |
| `build/build_info.txt` | 1,562 B | `0A85197881AAE3EFAE5C86DE3C18ACAD352F2B4718569EFF162722DAFA643F7C` |
| `unit/jvm_tests.txt` | 280 B | `5456766EB295658BE6F5807ECD6B72E5F352065056B8FE6C08DC886218699452` |

- 构建信息一致：vc72 / versionName 3.0.0-beta.7 / minSdk 21 / targetSdk 34，v1/v2/v3 签名 true，证书 SHA-256 `ab3adb4388901843afc76e19f03772806a0c54ef3f2d3309b3fde54471170072` 与旧版 2.4.9 相同。
- 证据包 `dist/Stage8-Evidence-and-Android.zip`（1,511,875 B，05:57:56）存在；本次未解包复核其逐文件哈希。

### 4.2 真机矩阵逐格核对（e2e/）
逐格交叉检查 `report.json`、`session_summary.json` 的 `touch` 快照、`record.jsonl`/`events.jsonl` 行数、`adb_log.jsonl` 命令与 `REPORT.md` 表格：**全部一致**。

| # | 证据格 | 原始关键数值（复核一致） | 判定 |
|---|---|---|---|
| 1 | `old-apk-compat/` | ok=true；touch: auth=compat, clients=1, legacy_clients=1, authd=0, rejected=0, events=49, received=49, double_clicks=1；record=61（49 MOVE, LEFT 5/5, RIGHT 1/1）；四手势序列 4/4 | PASS |
| 2 | `old-apk-strict/` | ok=true；clients=6, rejected_auth=6, failure_lines=5, cooldown_lines=1, legacy=0, authd=0, events=0, record=0；22 次快速点击 | PASS（拒绝+限流） |
| 3 | `new-apk-strict-pass/` | 原 report **ok=false**：唯一失败 `drag MOVE tick (24594,22519) outside box … at #51`；其余：authd=1, rejected=0, legacy=0, events=49, received=49, record=61（49 MOVE），double_clicks=1；`reanalysis_drag_margin24.json`: ok=true, cursor=61/61, matched tap4/double-tap8/drag42/long-press7（容差 4→24 tick 离线复算） | PASS（功能），见 OBS-5 |
| 4 | `new-apk-strict-wrongkey/` | ok=true；auth=strict, clients=4, rejected_auth=4, authd=0, legacy=0, events=0, record=0；日志含 `触摸认证失败` | PASS（拒绝不降级） |
| 5 | `new-apk-compat-wrongkey/` | ok=true；auth=compat, clients=4, rejected_auth=4, authd=0, legacy=0, events=0, record=0 | PASS（compat 也不降级） |
| 6 | `new-apk-compat-nokey/` | ok=true；clients=1, legacy_clients=1, authd=0, rejected=0, events=2, record=4（tap）；日志含 `旧版手机客户端（未认证）已连接` | PASS（旧行为 legacy） |
| 7 | `new-apk-oldhost-legacy.json` | ok=true；logcat `05:36:59.920` 启动（auth=key:630dcd29）→ `05:37:01.982 input host sent no challenge, continuing as legacy client` → `input channel connected to 127.0.0.1:27184`（约 2.06 s）；server_log 监听/已连接；stats events=35, clients=1；events=1 tap + 1 swipe（down+31 MOVE+up）；`old_host_harness.py` 无 challenge 逻辑 | PASS（旧 host 兼容） |
| 8 | `new-apk-strict-lifecycle/` | 原 report ok=false（record_matches 2/3：after_sleep 缺 tap）；authd=1, rejected=0, legacy=0, events=6, notices=2, record=8（initial tap + after_home tap）；SLEEP→WAKEUP surface 重建、SCREEN_OFF/ON 通知到达；设备安全锁屏 `NotificationShade`/`mDreamingLockscreen=true` | PARTIAL（设备限制，非应用缺陷） |
| — | `failed_attempts/`（4 格） | 4 格均 ok=false 并如实归档：no-device-secret、no-extra-session-launch、short-duration、old-apk-compat-privacy-dialog；说明未把失败运行伪装为通过 | 证据诚实 |

- 第 3 格轨迹复核：第 51 号拖拽 MOVE tick (24594,22519) 超出终点盒 (+11,+8 tick)，第 52 条回到精确终点 (24583,22511)，随后 LEFTUP；同为旧版 APK 的第 1 格无此末采样。轨迹形态支持“adb swipe 额外末采样”，不是目标/坐标公式错误；但把 MOVE 盒容差从 4 tick 放宽到 24 tick 属**事后离线复算**，原始 report 保留为 ok=false、REPORT.md §4 表已明示，验证者认为透明且可接受（OBS-5），不作为 MAJOR。
- 脚本溯源（MINOR-1/2）：各 report.json 记录 `script_bytes/script_sha256`：旧 APK 两格为 81,883 B / `540942df…`（frozen 05:08:27）；新 APK 各格为 82,958 B / `1ee0b425…`（frozen 05:33:26）；均指向 `D:\probe_test\droid-extend-s8\tools\tmp\stage8-touch\e2e_stage8.py`。归档 `scripts/e2e_stage8.py` 为 83,128 B / `55edc5d2…`（第 731 行 `margin = 24`），与所有 report 记录的哈希均不同 → 归档脚本是**事后版本**，原始运行脚本未保存；`scripts/reanalyze_strict_pass.py` 硬编码上述绝对路径并导入该处的 e2e_stage8 再写 reanalysis JSON → 归档脚本不可自包含复跑。REPORT 结论与原始数据一致，但复现链有缺口。

## 5. 验收文档事实核对（06:01 时点）
- `docs/阶段8-Android客户端适配.md` 与 `docs/STAGE8_ANDROID_CLIENT_AUTH.en.md` 均已完成（mtime 05:55），中英文要点一致：范围、验收状态 PASS、交付物、源码差异/行号、构建产物 157,987 B / `41983970…c8ce`、证书 `ab3adb43…`、vc72/3.0.0-beta.7、JVM 结果（all passed / 28/28 / 15/15）、真机矩阵 7 PASS + 1 PARTIAL、关键修复 300→2000 ms 与 adb reverse accept ~1.06 s、旧 host 约 2.06 s、边界与 UNVERIFIED-1..7、beta.8 不含阶段 8/随 beta.9、发布事实待回填 `[[RELEASE_FACTS]]`、回退与发布清单。
- 与源码/证据逐项核对：TouchAuth 194 行、TouchMath 常量与方法、InputClient 常量/握手/退避、MainActivity 设置页与 `touch_secret`、`build.py`/`ci.yml` 钩子、`REPORT.md` 数值均一致（行号指向准确）。
- 需注意的陈旧/待更新表述（OBS-6/7）：① 文档 §1.2 仍写“本轮未做独立 verifier 报告”、UNVERIFIED-7 列“独立 verifier 复审”——本报告落盘后应由 lead 更新验收文档并重生成 `EVIDENCE-INDEX.md` 纳入本报告；② 文档把 3.0.0-beta.7/vc72 写作构建时点版本、并称“主树 dist 未被本任务修改”，在文档写作时点为真，但当前主树 `dist/DroidExtend.apk` 已是 162,083 B/`5a73c954…`（含阶段 8 类），发布收尾时需以 beta.9 正式产物回填 §7.3；③ 英文 §1 写 `TouchAuthTest: 28/28 assertions passed`，而 `unit/jvm_tests.txt` 原行为 `TouchAuthTest: 28/28 passed`（措辞轻微不一致）。

## 6. 问题清单

### BLOCKER / MAJOR
- 无。

### MINOR
- **MINOR-1（证据可复现性）**：归档 `docs/evidence/stage8/scripts/e2e_stage8.py`（83,128 B / `55edc5d2…`）与 7 格 report.json 记录的运行脚本哈希（旧 APK 81,883 B / `540942df…`；新 APK 82,958 B / `1ee0b425…`）均不同；原运行脚本未归档，且归档版本把拖拽容差设为 `margin = 24`。影响：无法逐字节复现原始真机运行/原始失败。建议：归档“运行时的脚本快照”并在 report.json 里保留其哈希对应关系；保留原始脚本与事后 reanalysis 版本分开命名。
- **MINOR-2（复算脚本不可移植）**：`docs/evidence/stage8/scripts/reanalyze_strict_pass.py` 第 2–4 行硬编码 `D:\probe_test\droid-extend-s8\tools\tmp\stage8-touch` 与 evidence 路径，从主树无法直接复跑。建议改为相对脚本/参数路径，并在提高容差前先记录原始失败与轨迹分析。
- **MINOR-3（旧 APK 夹具未随主树保留）**：验收文档引用的旧 APK 路径 `tools/tmp/stage8-touch/fixtures/DroidExtend-2.4.9.apk`（153,891 B / `57D56F77…`）在主树当前不存在，`docs/evidence/stage8/**` 也未归档该二进制（证据索引未列出；`dist/Stage8-Evidence-and-Android.zip` 未解包核查）。影响：回退/兼容两格无法从主树独立复跑。建议在证据目录或发布附件保留夹具并给出哈希；或明确其仅存在于实施 worktree。

### OBS
- **OBS-1**：`TouchAuth.isChallenge` 未校验 challenge 的 `y/version==1`（只查 action==7 与 x==0xA001）；不影响 proof/拒绝语义，建议与主机侧校验对齐。
- **OBS-2**：`InputClient.java` 类顶注释仍写 300 ms 窗口（实际常量 2000 ms），陈旧注释。
- **OBS-3**：2000 ms challenge 窗口与旧 Python host 2.06 s 实测接近（验收文档 OBS-3 已自述）；若主机 accept >2 s，带密钥客户端先走 legacy 后被 strict 拒绝并退避，可能重连循环。建议后续在主机文档/GUI 透传时统一超时策略。
- **OBS-4**：验收文档中旧 APK 与无密钥新 APK 在 compat 下可连接的原因是当前 GUI 仍走旧 Python host（等价 auth off），阶段 8 认证仅在 CLI host 路径端到端验证；需阶段 7/10 透传 `--touch-auth`/`--touch-secret` 与主机指纹展示（文档已列 UNVERIFIED-3/5）。
- **OBS-5**：第 3 格原始 `report.json` 为 ok=false，通过把拖拽 MOVE 盒容差由 4 tick 放宽到 24 tick 离线复算得 ok=true；轨迹证据（额外末采样 +11,+8 tick 后回到终点再 UP）支持判定为目标外采样，原始失败与复算均保留并披露，验证者接受该结论；但验收文档应明确“原始 report 未重跑、以 reanalysis 作为通过依据”。
- **OBS-6**：验收文档 §1.2/UNVERIFIED-7 的“未做独立 verifier”表述在本报告落盘后过期；`EVIDENCE-INDEX.md` 需重新生成以纳入 `verifier-report.md`（当前索引 135 files / 8,810,858 bytes，未含本报告）。
- **OBS-7**：主树 `dist/DroidExtend.apk` 已于 05:52:59 变为 162,083 B / `5a73c954…`（dex 含阶段 8 类），非阶段 8 证据产物；beta.9 发布事实（commit/tag/URL/APK 哈希/CI）尚未产生，`[[RELEASE_FACTS]]` 仍待回填。
- **OBS-8**：本机 PATH 无 git，未能独立核对 merge commit `14fe09d` / 工作树状态；源码 mtime 05:51:52 与证据/文档时点一致，合并关系依 lead 与文档所述。

### GAP
- **GAP-1**：真机矩阵由实施方 harness 在同一设备执行，验证者**未独立在真机重放**（仅交叉核对 report/record/events/session_summary/adb_log/logcat 与脚本逻辑），无法独立排除设备端时序偶发因素。
- **GAP-2**：未端到端执行 `python android\build.py`（避免覆盖 `dist`、缺 Android SDK/签名环境）；JVM 套件独立复跑通过，`build.py`/`ci.yml` 仅静态审阅，APK 签名/badging 引用 `build_info.txt` 未由验证者用 `apksigner`/`aapt2` 重验。

### UNVERIFIED
- 双指滚动真机灵敏度/方向（`adb shell input` 仅单指）；由 `TouchMathTest` 与阶段 6 loopback 数学覆盖。
- 安全锁屏解锁后的点击（第 8 格 after_sleep 被 keyguard 拦截）；锁屏/唤醒通知与画面重建本身已验证。
- 真实 GUI 主机密钥透传与严格模式端到端（beta.7/beta.8 GUI 走旧 Python host 等价 auth off）及主机侧指纹展示；交接阶段 7/10。
- 人工真机确认（双指滚动、解锁点击、两端指纹对照、MIUI 安装确认坐标 (1428,1247)）。
- beta.9 正式 APK（含 vc74 版本 bump 后重建、dist 当前 162,083 B 产物与发布资产）与 `[[RELEASE_FACTS]]`。
- 旧 APK 2.4.9 夹具在主树不存在，回退两格仅按归档证据审查。

## 7. 结论

**PASS（仅限阶段 8 冻结边界）**。阶段 8 客户端实现与阶段 6 主机协议（AUTH=7、HMAC proof、4×9B 响应、strict/compat 语义）逐字节对齐；错误密钥不降级、退避与 2000 ms 超时语义正确；滚动归一化 `k=videoWidth/viewWidth` 两轴同比例；设置页/Prefs/`am start --es touch_secret` 与构建/CI 钩子齐备；三个 JVM 套件独立复跑全部通过；真机矩阵 7 格 PASS + 1 格 PARTIAL，证据交叉一致、失败运行如实归档。无 BLOCKER/MAJOR。3 项 MINOR 均为证据可复现性问题（运行脚本版本未归档、复算脚本硬编码路径、旧 APK 夹具未随主树保留），建议在 beta.9 发布收尾时顺手补档，不阻塞阶段 8 验收。

## English Summary

**Verdict: PASS (Stage 8 frozen scope only), no BLOCKER/MAJOR.**

- **Object**: main tree `D:\dsh projects\droid-extend` (merge `14fe09d`), Android client touch auth (AUTH=7 HMAC-SHA256 proof + 4×9B responses, strict/compat no-downgrade, 2000 ms challenge timeout, exponential backoff), scroll normalization `k = videoWidth / viewWidth`, settings/Prefs/`am start --es touch_secret`, JVM test hooks in `android/build.py` and `.github/workflows/ci.yml`. Source hashes recorded in §1.1.
- **Independent JVM rerun** (Temurin 21.0.12.1, direct `javac`/`java`, not `build.py` to avoid overwriting `dist`): `InputQueueTest: all checks passed`, `TouchAuthTest: 28/28 passed`, `TouchMathTest: 15/15 passed` — all exit 0, matching `unit/jvm_tests.txt`.
- **Source review**: constants, HMAC proof and frozen vector (`challenge 0701a0010044332211`, `proof f1025801822045d2e282f36783648e02`, 4 response records) align with Stage 6 `dx-input/src/auth.rs`; `InputClient` never downgrades on wrong key, rejects EOF/bad challenge, reads legacy hosts via 2000 ms silence, backs off 1→2→4→5 s; scroll uses one scale for both axes; secret precedence is intent extra → Prefs; save validates 64-hex and displays an 8-hex fingerprint.
- **Evidence audit**: all 7 formal e2e cells and 4 `failed_attempts` cross-checked (report/touch snapshot/record/events/adb_log) and consistent with `REPORT.md`; matrix = 7 PASS + 1 PARTIAL (lock-screen keyguard limitation, device boundary). Old-APK compat is accepted once as legacy; old-APK strict rejected and rate-limited; wrong key rejected in both strict and compat with zero injection; new APK + old Python host waits ~2.06 s then continues as legacy; artifact 157,987 B vc72 SHA-256 `419839700D2AE33B83FC51209E4FE3AFEBEE036BDCD1DD511EE11EF2DEA9C8CE` with v1/v2/v3 signatures and the 2.4.9 certificate.
- **MINOR-1**: archived `scripts/e2e_stage8.py` (83,128 B, `55edc5d2…`, `margin = 24`) differs from the scripts recorded in every run report (81,883 B / `540942df…`; 82,958 B / `1ee0b425…`); original run scripts were not preserved. The row-3 raw report is `ok=false` due to one extra drag MOVE sample (11,8 ticks beyond the end box, returning to the exact endpoint before LEFTUP); the offline re-analysis with margin 24 yields `ok=true, matched 4/4, cursor 61/61`. Disclosed transparently and accepted as OBS, but reproducibility is incomplete.
- **MINOR-2**: `scripts/reanalyze_strict_pass.py` hardcodes absolute paths under `D:\probe_test\droid-extend-s8\...` and is not runnable from the main tree.
- **MINOR-3**: the old 2.4.9 APK fixture referenced by the acceptance docs is not retained in the main tree or stage8 evidence index (only its hash is documented).
- **OBS**: `TouchAuth.isChallenge` does not check y/version==1; stale 300 ms comment in `InputClient`; 2000 ms window is close to the old-host 2.06 s; beta.7/beta.8 GUI passes no auth flags (old Python host = auth off); release facts `[[RELEASE_FACTS]]` pending beta.9; docs still say “no independent verifier report” and `EVIDENCE-INDEX.md` must be regenerated to include this report; current `dist/DroidExtend.apk` is 162,083 B `5a73c954…` (post-merge build containing Stage 8 classes), outside this evidence set; git CLI unavailable so `14fe09d` was not independently verified.
- **Boundary**: beta.8 (153,891 B, vc73) predates Stage 8; Stage 8 ships with beta.9 (versionCode 74).
- **UNVERIFIED**: two-finger real-device scroll; tap after unlocking secure keyguard; real GUI secret passthrough and host fingerprint; human confirmation/MIUI install coordinates; beta.9 release build; old-APK fixture replay; independent on-device replay (evidence audited, not replayed); full `android/build.py` / signing verification.
