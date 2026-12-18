# 阶段8 Android 客户端适配与兼容矩阵 — 只读侦察与执行计划

> 工作目录 D:\dsh projects\droid-extend（rust-rewrite HEAD d6e7d25）。实施只改 android/、.github/workflows/ci.yml、tools/tmp/stage8-*、docs/；不碰阶段7 worktree。

## 0. 结论摘要
1. **最小改动**：新增纯 Java `TouchAuth.java`（HMAC-SHA256 向量/响应）；`InputClient` 连接成功后、首次写队列前，仅当配置了密钥时 ≤300ms 读 9B challenge 并同步写 4×9B response（单写线程，天然串行）；`MainActivity` 设置页加密钥输入/清除 + 滚动归一化（twoX 去掉 `*aspect`，两轴同乘 `k=videoWidth/viewWidth`，公式放纯 Java `TouchMath.java`）。
2. **密钥方案**：设置页“触摸认证”文本输入 64hex（Prefs key `TOUCH_AUTH_SECRET`，持久化；未设置=旧版行为；显示指纹）；加调试钩子 `am start ... --es touch_secret <64hex>`（仅内存、真机矩阵自动化）。QR 需相机+扫码库且阶段7 GUI 未接 Rust→不做，列阶段7/9 可选。主机固定 `--touch-secret <64hex>`（缺省每实例随机、重启失效），交接阶段7在 GUI 生成/显示。
3. **无需协议双栈**：旧 Python host 2.4.9 从不写客户端数据，action=7 落入 else 静默忽略不断连（host/touch.py:497-563）→新 APK 仅“连接后读 9B（300ms 超时）→是 0xA001 才回 4 条→否则 legacy 继续”。无密钥不读不回=旧 APK。**compat 下错误密钥不降级 legacy**：发 proof 失败在 strict/compat 都判认证失败+断开+限流（server.rs:425-466，compat 只放行不发 AUTH 的 legacy）。
4. 默认 compat 旧 APK 可用；strict 下旧 APK/无密钥新 APK 被拒（阶段6已做）。真机双指滚动 adb 不能注入 → JVM 单测+loopback 覆盖公式/40 单位阈值，真机标 UNVERIFIED。
5. 前台服务/保活不纳入默认改动（无 Service；审计 L849 待用户确认项③）；阶段8只做后台/切前台/锁屏真机验证并记录，失败再单独立项。

## 1. 现状盘点
### 1.1 源码结构与构建（无 Gradle，纯 Java）
- `android/AndroidManifest.xml`：package com.droidextend，versionCode=72、versionName=3.0.0-beta.7（v2.4.9 tag 5bcd20d 时 65；`git diff v2.4.9 HEAD -- android/` 仅 Manifest 两行，src/test 与 2.4.9 完全一致）；minSdk21/targetSdk34；权限 INTERNET、WAKE_LOCK、REQUEST_IGNORE_BATTERY_OPTIMIZATIONS；单 Activity MainActivity（exported/singleTask/fullUser/configChanges 全）；无 Service/Receiver/前台服务。
- `android/src/com/droidextend/`：MainActivity(1510 行)、StreamClient(624)、InputClient(253)、InputQueue(217)、VideoDecoder(986)、HudView、KeepAlive(122，仅引导 UI/厂商自启页)、Prefs(146，SharedPreferences "droidextend"，有通用 getString/setString)、Lang/AppLog/Stats/Terms/Anim。
- `android/build.py`(260)：aapt2 compile/link → javac(-source 8 -target 8，禁 -g:none) → D8(`tools/sdk/build-tools/r8-9.5.23.jar`；34.0.0 自带 R8 NPE) → 打包 → zipalign → apksigner v1/v2/v3 出 `dist/DroidExtend.apk`；keystore `android/droidextend.keystore`(pass/alias=droidextend)；`--debug` 出未签名 `dist/DroidExtend-unsigned.apk`。JDK 自动找（实测 .minecraft runtime），全量数秒~十几秒，无增量。
- 单测 `android/test/InputQueueTest.java`（纯 JVM main 10 用例）；CI `.github/workflows/ci.yml` android job 单独 javac InputQueue+InputQueueTest 后 `java -ea` 运行，刻意不跑 build.py/签名；guards job 校验 host/version.py、DroidExtend.iss、Manifest 三处 versionName 一致并跑 Python unittest。

### 1.2 触摸发送链路（当前无认证、不读流）
- `MainActivity.java:1011-1114 handleTouch`：单指 DOWN/MOVE/UP+长按500ms→UP+RCLICK；双指 gesture=2：`twoX=(x0+x1)*0.5*aspect`（L983-985）、`twoY=(y0+y1)*0.5`（L987-989），MOVE 差值 `input.scroll(dx,dy)`（L1070）；双指轻点(<300ms 且位移<24)→RCLICK（L1089-1098）。`VideoSurface` L92-151 在 fill/contain 都保持视频宽高比 aspect=videoW/videoH；`nx=x/getWidth()`、`ny=y/getHeight()`（L942-950）正确。
- `InputClient.java`：PORT=27184（L33-50）；UI 线程 `send()` L199 只入队；单后台线程 `loop()` L123：`synchronized(lock)` 内 `connect()`（L185，1200ms 超时、setTcpNoDelay、只取 OutputStream，**不读 InputStream**）→ `queue.drain(now,16)` → 锁外 `out.write/flush`，IOException 关 socket 后 700ms 重连；`touch()` L207；`scroll()` L211 将 float dx/dy 截为 signed i16 放 z 低/高 16 位；`notice()` L224；`flush()` L234 非发送屏障。
- `InputQueue.java`：9B 小端 <BHHI>（pack L204）；MOVE 折叠留最新（L76）；MAX_EVENTS=256 溢出清空并置 releaseWanted，下次 drain 先补 UP（L150）。M3 遗留（lastX/lastY 被 SCROLL/NOTICE 污染、溢出不清 pending MOVE 等）阶段8不扩大。

### 1.3 保活/重连
- 触摸通道无心跳/TCP keepalive；断线 700ms 重连；队列仅连上后 drain（上限256，无 TTL）。视频 27183 由 StreamClient 管：700ms 重连，断连60s→onDisconnected 释放常亮；与 27184 独立。
- Activity：onCreate L250 创建唯一 InputClient 从不重建；`startClientOnce` L1209 由 surfaceCreated 调用：`Terms.needsAccept` 时只弹 askPrivacy 并 return（不启动 input/stream）；接受后 input.start()+StreamClient.start()，`started` 后不重入。`stopStream` L1474：notice(APP_GONE)→flush(400)→input.stop()。onPause 仅 finishing 停（L1453）。KeepAlive.java 仅引导（电池优化/厂商自启页，含小米），无实际保活。

### 1.4 滚动单位
- 协议：SCROLL 的 z 低16位=signed dx=屏幕 x 方向，高16位=signed dy（手指向下为正）；主机 40 单位=1 格→±120 WHEEL/HWHEEL（dy>0→WHEEL+120，dx>0→HWHEEL+120）；`held(0<held<30s)` 忽略滚动（旧 host/touch.py:561-583、Rust 一致）。
- 问题：twoX 乘 aspect、twoY 不乘（注释 L974 意图换成视频像素），16:10 时水平灵敏度是垂直 1.6×。**推荐统一按视频像素**：onVideoSize（L1246-1255）记录 videoWidth/Height，`k=videoWidth/surfaceView.getWidth()`（view 保持 aspect 时=videoH/viewH），`dx=(avgX-lastX)*k, dy=(avgY-lastY)*k`；TAP_SLOP/RCLICK pointer0 保持不变（避免额外回归）。协议不变、两代主机通用，无需双栈。

### 1.5 现有测试/脚本与主机现状
- `tools/tmp/stage6-touch/e2e_touch.py`：真机+adb reverse+dx-app session run+tkinter 窗口或 record 注入+adb input tap/swipe 单指；手势 tap,double-tap,drag,long-press（GESTURE_SPECS L63）；analyze_device/analyze_strict/analyze_disconnect_hold；`--touch-auth off|compat|strict`、`--touch-secret`、`--inject win32|record`；L1424-1440 把 strict 一律当旧 APK 被拒。证据 `docs/evidence/stage6/e2e/run1-record、run2-win32、run3-strict(12/12)…`。
- **关键缺口**：当前发布 3.0.0-beta.7 的主机 GUI 仍走旧 Python host/session（等价 auth off）；Rust 认证仅 `dx-app session run --touch on --touch-auth ... --touch-secret ...` 可用（rust/dx-app/src/cli/session.rs:300-301,416-417,693-702；`--touch` 默认 off；auth 默认 compat；secret 缺省每实例随机）。阶段7 worktree 的 GUI 层也尚未接 touch-auth/secret。

## 2. Android 最小改动设计
### 2.1 协议对照（stage6-contract.md:15-20,99）
- 记录 9B 小端 <BHHI>；AUTH action=7；challenge x=0xA001 y=1 z=nonce(u32 LE)；response x=0xA101+i (i=0..3) y=1 z=proof 第 i 个 u32 LE（proof[4i..4i+4] 小端）。
- proof=HMAC-SHA256(secret32, ASCII "DroidExtend touch auth v1"(24B)||nonce_le(4B)) 前 16B。
- 测试向量 secret=00..1f、nonce=0x11223344 → challenge `0701a0010044332211`；proof `f1025801822045d2e282f36783648e02`；4 条响应 `0701a10100f1025801` `0702a10100822045d2` `0703a10100e282f367` `0704a1010083648e02`。
- 主机：strict 认证前任何非 AUTH→失败；compat 首个普通记录前未认证→Legacy 放行（server 级一次性 legacy_clients++/日志）；认证成功→Authenticated；错 proof/乱序/缺片→失败断开。限流：10s 滑窗失败≥5→10s cooldown（日志 `触摸认证失败次数过多，暂停接受连接 10 秒`），cooldown 期间 accept 直接关（无 challenge）。

### 2.2 新增 `TouchAuth.java`（纯 Java，无 Android 依赖）
常量 ACTION=7、CHALLENGE_X=0xA001、RESPONSE_X_BASE=0xA101、VERSION=1、PROOF_LEN=16、RESPONSES=4、PREFIX=ASCII 字节、READ_TIMEOUT_MS=300。方法：`isChallenge(byte[9])`（action==7&&x==0xA001&&y==1）；`proof(secret32,challenge9)`（challenge z 原样作 nonce_le，`Mac.getInstance("HmacSHA256")`）；`responses(challenge9)` 返回 36B 完整 4 条 9B 记录（逐字段 LE）；`parseSecretHex(String)`（trim、严格 64 hex、大小写均可、失败 null）；`fingerprint(secret)`（设置页显示摘要）。

### 2.3 `InputClient.java` 握手状态机/并发/限流
- 新字段 `private volatile byte[] authSecret;` + `setAuthSecret(byte[])`（拷贝，null 清除）+ `reconnectWithSecret(byte[])`（保存并关闭当前 socket 触发重连；设置页用）。startClientOnce 在 input.start() 前 setAuthSecret。
- `connect()` 返回 LEGACY_OK/AUTHENTICATED/FAILED：TCP connect+setTcpNoDelay 后：
  - 无密钥：不读，直接 legacy（零延迟）。
  - 有密钥：`handshake(socket)`：`setSoTimeout(300)`，deadline=now+300ms 循环 read 到满 9B/EOF/超时：
    (a) 超时（旧主机不写）→legacy 继续，恢复 setSoTimeout(0)；
    (b) EOF/IOException（含 cooldown 期间主机立即关）→FAILED：关 socket、不进 loop、等待重连（不可当 legacy 写）；
    (c) 满 9B 且 isChallenge→计算响应用 `socket.getOutputStream().write(36B); flush()`，`Log.i(TAG,"touch auth response sent")`，恢复超时后正常 drain；验证失败主机断开→后续 write IOException→close+重连；
    (d) 9B 非 challenge（现有主机不会发生）→按契约 legacy。
- **顺序/并发**：响应在 connect 内、首次 drain 前同步写出；UI 线程只入队普通记录不会交错；**不要把 AUTH 放 InputQueue**（受 MOVE 折叠/溢出/releaseWanted 影响）；单后台线程读写无需新锁。
- **锁持有**：现 loop 在 synchronized(lock) 内 connect，300ms 超时会让 UI send() 最多阻塞 300ms（仅旧主机首连）；建议 connect 移到锁外、仅赋值 socket/out 进锁并在结束前检查 running（stop 期间完成则立即关）。
- **失败退避**：错误密钥 700ms 重连约 4s 累积 5 次失败触发 cooldown；建议握手失败等 1s→2s→4s（上限5s），旧主机超时不算失败。日志：`touch auth ok` / `touch auth rejected or host closed` / `touch auth disabled (no secret): legacy`。

### 2.4 密钥配置/传递方案评估
- **A 设置页文本输入（主方案）**：AlertDialog+EditText(密码样式/monospace/hint 64 hex)→校验→Prefs `TOUCH_AUTH_SECRET`，可清除；状态显示未设置/已设置指纹；无相机/主机依赖、升级保留 prefs；明文存 app 私有目录（威胁模型可接受）。
- **B Intent extra 一次性（自动化钩子）**：`am start -n com.droidextend/.MainActivity --es touch_secret <64hex>`（仅内存不落盘；`--ez touch_secret_clear true` 可清）供真机矩阵切换；导出 Activity 可被同机 app 传错密钥致认证失败（低风险，文档注明）。
- 不采用：C 测试 build config（测的不是发布 APK、不可换）；D QR（需相机+扫码库+阶段7生成端，推迟）；E host 流内下发（要改视频协议、旧 host 不支持）。
- 阶段8文档+阶段7交接：主机固定 `--touch-secret <64hex>`（生成示例 `python -c "import secrets;print(secrets.token_hex(32))"`；`dx-app input auth-vector` 验证向量）；不传则重启即失效、手机保存密钥会认证失败；strict 需主机+手机都配；不配手机走 compat legacy。

### 2.5 `MainActivity.java` / `Prefs.java` / `Lang.java`
- 设置页（showSettings L370；ScrollView L695；控件辅助 L747-821 可复用）：新增“触摸认证”分组：状态文本（未设置=兼容旧版 / 已设置指纹）、“输入密钥”→AlertDialog+EditText→TouchAuth.parseSecretHex→成功存 Prefs+`input.reconnectWithSecret`；失败报错；“清除密钥”→清 Prefs+`input.setAuthSecret(null)`（重连回 legacy）。文案加 Lang 中英。
- onCreate 读 intent extra `touch_secret`/`touch_secret_clear` 到临时字段（不写 Prefs）；startClientOnce 中 input.start() 前按“intent 临时值优先，否则 Prefs”设置 secret。注意隐私未同意时 startClientOnce 提前 return（e2e 若 `pm clear` 需先点同意）。

### 2.6 滚动归一化
- MainActivity 加 `videoWidth/videoHeight` 字段，onVideoSize L1246-1255 记录；videoWidth≤0 或 view 宽≤0 时 k=1。
- 删/修 `toVideo`（未用）与 `twoX` 的 `*surfaceView.getAspect()`：`twoX=(x0+x1)*0.5f`、`twoY=(y0+y1)*0.5f`；双指 MOVE：`k=TouchMath.scrollScale(videoWidth, surfaceView.getWidth()); dx=(mx-lastCx)*k; dy=(my-lastCy)*k; input.scroll(dx,dy)`。`TouchMath.scrollScale` 返回 viewW>0&&videoW>0?videoW/viewW:1f；InputClient.scroll 仍负责 int16 clamp/pack。双指轻点 moved 仍用 view px 与 24 比（X 略严于旧版，记录已知差异）；RCLICK 坐标不改。

## 3. 兼容矩阵与验证方法
| 客户端 \ 主机 | 旧 Python host 2.4.9（=beta.7 GUI，等价 off） | 新 Rust host off | 新 Rust host compat | 新 Rust host strict |
|---|---|---|---|---|
| 旧 APK 2.4.9(65) | 正常（手势/滚动/通知） | 正常 | **legacy 放行**：首个普通记录→Legacy；legacy_clients 仅+1一次、日志 `旧版手机客户端（未认证）已连接: {addr}（兼容模式放行）`；注入正常；rejected_auth=0、authenticated_clients=0 | **拒绝**：首个普通记录→`触摸认证失败: {addr}`、rejected_auth++、断开不注入；10s 内 5 次→10s cooldown 日志；cooldown 期间连接立即被关 |
| 新 APK 无密钥 | 正常（不读流，无额外延迟） | 正常（等 300ms 超时后 legacy） | legacy 放行（同旧 APK） | 同旧 APK 被拒（等价旧版） |
| 新 APK+正确密钥 | **兼容旧主机**：旧 host 不写→300ms 超时→legacy，手势正常（首连多 300ms） | 300ms 超时→legacy 正常 | **认证成功**：challenge→4 响应→Authenticated；authenticated_clients++、legacy_clients=0、rejected_auth=0；手势全通 | **认证成功**：同上，无失败日志，手势全通 |
| 新 APK+错误密钥 | 300ms 超时→legacy 正常 | 300ms 超时→legacy 正常 | **认证失败+限流**：proof 错→`触摸认证失败`、rejected_auth++、断开不注入；5 次/10s→cooldown（**不降级 legacy**） | 同左 |
补充：cooldown 期间所有客户端 accept 直接关无 challenge，新 APK 握手读到 EOF 应重连等待，10s 后恢复；compat legacy 计数为 server 级一次。

### 3.1 每格可执行验证
- **旧 APK+compat**：复用 stage6 run1/run2（源码与 2.4.9 相同）；阶段8用显式旧 APK 夹具重跑并记录 sha256。
- **旧 APK+strict**：复用 `e2e_touch.py --touch-auth strict --inject record`（stage6 run3-strict 12/12 含 tap-burst/rapid-taps 限流），装旧 APK 复跑留证。
- **新 APK+正确密钥（strict/compat）**：扩展 e2e `strict-pass`/`compat-pass`（`--inject win32` 与 `record` 至少各一跑）：summary.touch authenticated_clients≥1、legacy_clients=0、rejected_auth=0、events>0；日志含 `触摸通道已连接` 且无 `触摸认证失败`；tap/double-tap/drag/long-press 均注入（win32 验真实光标±3px）。
- **新 APK+错误密钥（strict/compat）**：`strict-fail`/`compat-fail`：断言 rejected_auth>0、authenticated_clients=0、legacy_clients=0、有 `触摸认证失败` 日志、rate_limit_logged 且一次、无注入（自动 700ms 重连会累积 5 次失败触发 cooldown）。
- **新 APK 无密钥+compat**：`compat-legacy`：expect_injection=True、legacy_clients≥1、authd=0、rejected=0、日志 `旧版手机客户端（未认证）已连接`。
- **新 APK+旧 host**：`tools/tmp/stage8-touch/old_host_harness.py`：import host/touch.py，`TouchServer(port=27184, injector=Recorder(), log=捕获)`（不触桌面/视频）；`adb reverse tcp:27184 tcp:27184`；手动 `am start ... --es touch_secret HEX`；2s 后 adb input tap/double/drag/long-press；断言旧 host 日志 `触摸通道已连接`、events/recorder 收到 1..6 手势记录（无 action7）。连不上 27183 不影响触摸。
- **协议/限流 loopback（无设备）**：`tools/tmp/stage8-touch/protocol_matrix.py` 假客户端直连 `dx-app input serve --auth off|compat|strict --secret HEX --inject record --record file --duration ... --json`：有效向量→authed=1 且记录处理；错 proof→失败/cooldown 日志；legacy 首记录 compat 放行/strict 拒；cooldown 期 accept 无 challenge；SCROLL dx/dy=±40 步进→±120 WHEEL/HWHEEL 方向/余量；可固化 tests/。
- **滚动归一化**：JVM 单测（同视口位移不同分辨率映射同视频像素、dx/dy 等权、退化/clamp）；Python 旧/新公式各生成 SCROLL 记录喂 dx-app 与旧 host harness 对比 40 单位格数（旧水平 1.6×、垂直一致）；真机双指不能 adb 注入→UNVERIFIED，可选人工录屏入 manual/。
- **后台/切前台/锁屏**：session 中 `adb shell input keyevent KEYCODE_HOME`→3s→`am start`→tap；`KEYCODE_POWER` 锁屏→解锁→tap；记录 logcat/截图/report（期望 onPause 不停流、回前台可触摸；若被小米杀后台记录风险并建议前台服务立项）。

## 4. 构建/签名/版本与回退
- **构建**：`C:\Python314\python.exe android\build.py`；需可写 TEMP/TMP（如 `%LOCALAPPDATA%\Temp`），否则 adb `cannot open ...\Temp\adb.log`。无增量，全量数秒~十几秒；产物覆盖 `dist/DroidExtend.apk`，先备份。
- **版本**：Manifest 72/3.0.0-beta.7；设备已装 2.4.9(65)，同包名同签名→`adb install -r dist\DroidExtend.apk` 直接升级。CI 校验三处 versionName 一致→开发期不单改 Manifest（保留 72 可装）；作 beta.8 发布用 `release.set_version('3.0.0-beta.8')`（versionCode→73，同步 host/version.py 与 iss）+`release.build_apk()`。
- **签名**：keystore 已存在（alias/storepass=droidextend）；证书 SHA-256 `ab3adb4388901843afc76e19f03772806a0c54ef3f2d3309b3fde54471170072` 与设备已装 2.4.9 一致（v1/v2/v3 true）；勿重建/丢失 keystore；证据保存 `apksigner verify --print-certs` 输出。
- **旧 APK 夹具/回退**：已只读提取设备 2.4.9 APK 到 `tools\tmp\stage8-recon\DroidExtend-2.4.9-installed.apk`（153,891B，SHA-256 `57D56F77046FC938EAB3CABA0640371DA058099B3C4A449117783EF4DF5005A2`），建议复制到 `tools/tmp/stage8-touch/fixtures/` 与 `docs/evidence/stage8/build/`（或 tag v2.4.9 重建核对；dist\Setup-2.4.9.exe 在）。回退：`adb install -r -d <2.4.9.apk>`；旧主机回退：`--touch-auth off`/v2.4.9 host/touch.py/Setup-2.4.9.exe；先备份当前 dist beta.7 APK。
- **CI**：ci.yml android job 的 javac 列表加 TouchAuth.java、TouchMath.java、TouchAuthTest.java（纯 Java），加 `java -cp ... com.droidextend.TouchAuthTest` 步骤。

## 5. 测试与证据计划
### 5.1 单元测试（JVM）
- 新增 `android/test/TouchAuthTest.java`（main 风格同 InputQueueTest）：向量 secret 00..1f/nonce 0x11223344 逐字节断言 challenge 解析、proof、4 条响应；非 challenge（错 action/x/y/长度）false；hex 解析（64 合法、大写、奇数/非hex/过短/空格失败）；边界 nonce 0/0xFFFFFFFF。
- 新增 `android/test/TouchMathTest.java`（或并入）：scrollScale、dx/dy 等权、不同分辨率、videoW/viewW=0 退化、int16 clamp。
- 既有 InputQueueTest 必须 10/10。

### 5.2 真机手势回归（d1de99c4 小米平板 24091RPADC Android17 2136x3200）
- adb 可注入：tap、double-tap、drag(600ms)、long-press(1200ms→UP+RCLICK)；two-finger scroll/双指轻点不能 adb 注入→UNVERIFIED（TouchMathTest+loopback+可选人工）。
- 证据目录 `docs/evidence/stage8/e2e/<run>/` 每 run 存 report.json、session_summary.json、session_stdout/stderr、trace.jsonl、record.jsonl、events.jsonl、adb_log.jsonl、logcat.txt、package_info.txt、desktop.json：
  1. run1-old-strict（旧 APK+strict，被拒 12/12+限流）
  2. run2-old-compat（旧 APK+compat，legacy 放行+注入）
  3. run3-new-strict-pass（新 APK+正确密钥+strict，win32 光标+record；authd≥1/rejected=0/legacy=0/无失败日志）
  4. run4-new-strict-fail（新 APK+错误密钥+strict，拒绝+cooldown 日志+无注入）
  5. run5-new-compat-pass（新 APK+正确密钥+compat，认证成功+注入）
  6. run6-new-compat-legacy（新 APK 无密钥+compat，legacy=1+注入，证明默认兼容）
  7. run7-new-oldhost（新 APK+正确密钥+旧 Python host harness，300ms 超时→legacy，手势到达旧 host）
  8. run8-background-lock（后台/切前台/锁屏触摸回归）
  9. 可选 run9-new-compat-fail（新 APK 错误密钥+compat 不降级）
- 另 `docs/evidence/stage8/{unit,loopback,build,manual}/` + `EVIDENCE-INDEX.md`（含 sha256，可复用 tools/tmp/stage6-release/build_evidence_index.py 生成）。

### 5.3 e2e_touch.py 扩展（复制为 tools/tmp/stage8-touch/e2e_touch.py）
- 新参数：`--expect-auth {legacy,strict-fail,strict-pass,compat-pass,compat-legacy}`；`--install-apk <path>`（-r、必要时 -d；记录前后 dumpsys versionCode/签名）；`--launch-secret <hex>`（session 不传 `--launch`、保留 `--ensure-reverse`；e2e 自己 `adb shell am start -n com.droidextend/.MainActivity --es touch_secret <hex>` 并唤醒）；`--old-host`（跳过 session，起旧 TouchServer harness，复用同一手势循环）；`--logcat`。
- 断言改造：is_strict 不再一律 expect_auth_failure，由 `--expect-auth` 决定 expect_injection（pass/legacy=True，fail=False）与日志断言；新增 analyze_authenticated / analyze_auth_fail / analyze_legacy（检查点见 §3.1）。
- **取证注意**：server.rs:425-436 对 AUTH 记录在进入 injector 前 `continue`，`--inject record` 的 record.jsonl **只含 1..6 普通记录、不含 action=7**；AUTH 字节正确性靠 TouchAuthTest + Python loopback 证明，真机靠 summary 计数+主机日志+无失败日志证明。
- 兼容 win32 真实光标校验与 record 注入、默认 rect 300,200,900,500；adb 前设可写 TEMP。

## 6. 风险/未知与里程碑
### 6.1 风险与未知
1. **主机 GUI 缺口**：beta.7 GUI/旧 session 仍 Python host（无认证），Rust 认证仅 `dx-app session run` CLI；阶段7 GUI 未接 touch-auth/secret。阶段8用 CLI e2e 可行，但用户经 GUI 用 strict 需阶段7透传+密钥生成/显示，报告写明交接。
2. **密钥运维**：host 不传 --touch-secret 重启随机→手机密钥失效；文档/GUI 需强调固定密钥。
3. **待用户确认（审计 L849）**：默认不改 Java/重写；仅认证握手+滚动归一化；前台服务/常驻通知/targetSdk 升级——本计划不做，仅验证记录。
4. **设备/用户配合**：d1de99c4 需空闲且用户确认（`--confirm-device` 会 force-stop、改 adb reverse、安装/降级 APK）；锁屏需解锁；人工双指可选。
5. **构建环境**：无 Gradle/离线；JDK 由 build.py 找 .minecraft runtime；apksigner.bat 需 Java；TEMP 不可写需设置；git 不在 PATH；不从工作区运行 exe（e2e 复制 dx-app 到 %LOCALAPPDATA%\Temp）。
6. **签名**：`android/droidextend.keystore` 必须保留。**首启隐私弹窗**：`pm clear` 后 startClientOnce 因 Terms.needsAccept 直接 return，需先点同意；`-r` 升级保留数据避免。
7. **限流副作用**：错误密钥 run 触发 10s cooldown，run 间留间隔，e2e duration 覆盖 cooldown 后行为；旧 host harness 正常 shutdown 释放端口/线程。
8. **真机多指 UNVERIFIED**；归一化后水平灵敏度约降至 0.625×（16:10，预期修复）写入报告。
9. **未修 M3 遗留**（InputQueue lastX/lastY 被 SCROLL/NOTICE 污染、RCLICK pointer0 等）记录后续。

### 6.2 里程碑（30/60 分钟，按接着实施）
- **0–10min 准备**：设 TEMP；备份 dist/DroidExtend.apk 与旧 APK 夹具；跑基线 `python android\build.py` + apksigner verify；用现有 dx-app.exe input serve 跑通 protocol_matrix.py loopback（strict/compat/off、限流）。
- **10–30min 最小认证+验证**：实现 TouchAuth.java + InputClient 握手 + TouchAuthTest 并更新 ci.yml；构建新 APK；`adb install -r`；扩展 e2e（--expect-auth/--launch-secret/无 --launch 启动）；跑 strict-pass（record+win32 至少一真手势）、strict-fail、compat-legacy、新 APK+旧 host harness；对照旧 APK strict/compat。**30min 检查点**：认证向量/矩阵核心四格通过；若卡环境/真机，先保 loopback+JVM 证据并上报阻塞。
- **30–60min UI/滚动/收尾**：设置页密钥输入/清除 + intent extra + TouchMath 归一化及单测；再构建安装跑单指手势回归（tap/double/drag/long-press）+ 滚动 loopback 对比；补 compat-pass、new+oldhost；后台/切前台/锁屏 smoke；回退旧 APK `adb install -r -d` 验证并装回新 APK；整理 docs/evidence/stage8 + EVIDENCE-INDEX + sha256 + 中英双语阶段8报告/变更/风险（标注双指 UNVERIFIED）。**60min 检查点**：矩阵所有可执行格有证据、旧 APK 可回退、风险与阶段7交接写明。
