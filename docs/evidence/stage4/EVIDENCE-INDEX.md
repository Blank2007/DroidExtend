# 阶段4真机证据索引（docs/evidence/stage4）

- 盘点时间：2026-12-18 00:25–00:36（Asia/Shanghai）；仓库 `D:\dsh projects\droid-extend`（分支 rust-rewrite）；任务 task-36。
- 口径：只读逐文件解析；未运行 admin_service、桌面、VDD、XML 的任何写命令；唯一写入是新建 `tools/tmp/stage4-evidence/` 与本文件。
- 判定图例：**通过**＝ok:true 且语义符合场景；**失败**＝ok:false/空文件且非负向用例；**预期失败**＝负向/故障注入用例按设计 ok:false 或被拒绝；**通过（带说明）**＝ok:true 但有回落、警告或仅第一轮证据。
- 代号：旧轮＝第一轮（12-17 23:21–23:37 的 `real-*`，含早期失败与第一轮修复后记录）；新轮＝第二轮（12-18 00:04–00:21 的 `real2-*`，修复迭代及最终轮）。旧轮证据不能单独当作最终状态。

## 1. 统计总览

### 1.1 盘点开始时的快照（本索引逐项覆盖的 75 个文件）

- 文件总数 **75**（无子目录）：`.json` 59、`.err` 9、`.out` 6、`.txt` 1；总字节 316,474 B。
- 59 个 .json 中 58 个可解析；`real-detach.json` 为 0 字节空文件（第一轮 detach 失败证据）。
- 其中 0 字节文件 4 个：`real-detach.json`、`real2-attach-missing-size.err`、`real2-attach-owned-mode-fix.err`、`real2-hz0-usage.err`。

### 1.2 按主题数量（合计 75）

| 主题 | 数量 | 备注 |
|---|---:|---|
| 基线 / 状态快照（status、scan、vdd status） | 11 | 旧轮 5 + 新轮 6 |
| VDD 启停 / release | 3 | vdd enable 旧/新各 1 + release 旧轮 1；reload-modes 单列 |
| extend / mirror / retarget | 15 | 旧轮 10（mirror 1 + extend 1 + retarget 8）+ 新轮 5（extend 1 + retarget 4） |
| attach / detach / stop | 14 | 旧轮 3（detach 空文件、detach-after-fix、stop）+ 新轮 11（含 2 个 .err 空文件） |
| 归属 gate | 10 | 5 对 .out/.err |
| self-heal / power-off | 10 | self-heal 旧 2 + 新 4；power-off 旧 1 + 新 3 |
| fix-display | 4 | 旧 2（含 badarg）+ 新 2（json/err） |
| XML CLI | 1 | 旧轮无 |
| reload-modes | 3 | 旧 1 + 新 2 |
| 帮助 / 用法 / 校验（topology validate、--hz 0） | 3 | 旧 1 + 新 2 |
| 门禁（Rust cargo test） | 1 | gates-rust-prebump.txt |
| **合计** | **75** | |

核对：11+3+15+14+10+10+4+1+3+3+1 = 75。说明：`real-reload-modes-2000x1200.json` 归 reload-modes（不在 retarget 15 内）；extend/mirror/retarget 的 15 = mirror 1 + extend 2 + retarget 12（旧 8、新 4）；`real-release-disable-fast.json` 归 VDD 启停/release；`real-fix-display-badarg.json` 归 fix-display；`real-topology-validate-after-enable.json` 与 `real2-hz0-usage.*` 归帮助/用法/校验。

### 1.3 盘点期间新出现、不计入上述 75 的文件（2 个）

- `gates-rust-frozen-verifier.txt`（3,721 B，2026-12-18 00:28:51）与 `verifier-report.md`（16,862 B，00:29:43）：由并行的 stage4-verifier（task-35）在我盘点过程中写入目录。它们不在最初的 75 文件快照内，本索引未逐行审阅；报告开头自述独立验证结论 PASS、最终冻结门禁 963 passed / 0 failed / 0 ignored、冻结 exe SHA-256 `3dd34c1cadd15e92e97487ff8d64196a41027a83fe36347a41054cd279cbaa7e`（仅转述其自述，不是本索引从原始证据复算）。目录条目数到收尾为 77；引用时请写明以 75 原始真机证据为准，还是把验证员产物另计。


### 1.4 00:36 之后新增的文件（本索引生成后由 lead 补记）

> 说明：本索引主体（§2–§5）逐项审阅的是 00:25–00:36 快照的 75 个原始真机证据；以下文件在快照后新增，由 lead 逐项核对后补记，不计入 §1.1–§1.2 的 75 个统计。目录当前条目数以 `Get-ChildItem` 实时清单为准。

| 文件 | 类别 | 关键结果 | 判定 |
|---|---|---|---|
| gate-nonadmin-status.out | 非提权只读探针（冻结 exe，普通权限） | JSON: admin=false，monitors=1（DISPLAY1 2560x1600@300 primary），bounds 0,0→2560,1600，vdd.state=node、enabled=false，foreign=20，ours=0 | 通过（基线对照） |
| gate-nonadmin-install-missing.out / .err | 非提权 `vdd install`（--root 指向空目录 `D:/probe_test/stage4-real/empty-root`） | rc=1，ok=false，code=3，message「安装脚本不存在：…\empty-root\tools/vdd_install.ps1」；status.admin=false；stderr 0 B；未弹 UAC、未写驱动 | 预期失败（缺文件，非提权） |
| real3-fake-install-{missing-root,partial,cancel,nonadmin-script,nonode,node-not-ok,ok}.json | 合成脚本夹具（`D:/probe_test/stage4-real/fake-root`，假 vdd_install.ps1 写 -Log/按 exit-code 退出） | missing-root→code3；partial→code3「驱动文件不完整：需要 …tools/vdd/vdd25/VirtualDisplayDriver 和 …nefconw.exe」；cancel(exit 1223)→code1223「UAC 被取消 —— 驱动没有安装。」；nonadmin-script(exit2)→code2；nonode(exit4)→code4；node-not-ok(exit5)→code5；ok→rc0 ok=true，log 回传 -Src/-Nef/-Dest，日志含「虚拟显示器驱动安装完成。」 | 合成通过（非真实驱动安装） |
| real3-fake-uninstall-{missing-root,cancel,fail,ok}.json | 合成脚本夹具（假 vdd_uninstall.ps1） | missing-root→code3；cancel(1223)→code1223「UAC 被取消 —— 驱动没有卸载。」；fail(exit5)→code5「卸载虚拟显示器驱动失败（退出码 5）。」；ok→rc0 ok=true，日志含「已卸载。」 | 合成通过（非真实驱动卸载） |
| gates-rust-frozen-verifier.txt | 独立门禁记录（验证员复跑，UTF-8） | 冻结 exe SHA256 3dd34c1c…cbaa7e；34 套件 963 passed/0 failed/0 ignored；fmt/clippy exit0；只读探针 18 项；语法负向 12/12；含 Cargo 日志路径与哈希 | 通过 |
| verifier-report.md | 独立验证报告（stage4-verifier / task-35） | 结论 PASS（限阶段4边界）；6 类 MAJOR 已修并关闭；MINOR-01（BAT 状态残留）、MINOR-02（main.rs 顶部注释过时）；OBS/GAP/UNVERIFIED 见报告；最终冻结哈希 3dd34c1c…cbaa7e 与 963/0/0 复核 | 通过（见报告原文） |
| EVIDENCE-INDEX.md | 本索引 | 由 `tools/tmp/stage4-evidence/evidence-index.md` 移入并补记本节；不参与真机证据计数 | 索引 |
| build-info.json | 构建与哈希清单（2,312 B） | baseline `978e0da`、实现 `c23e8a2`；`rustc`/`cargo` 1.100.1、`rust-toolchain.toml` 77c6db05…、`Cargo.lock` fd3ad607…；冻结 beta.4 dx-app 3,741,696 B / 3dd34c1c…；beta.5 发布构建 Setup 41,528,224 B / F4BC57EA…、APK 153,891 B / 1407E124…（vc70）、dx-app 2,278,912 B / 5CA1C5D6…；verifier-report 96,860 B / b6e4a0f2… | 通过（清单） |
| auto-release-3.0.0-beta.5.json、github-actions-rust-ci-045e069.json | 发布后归档（2026-12-18 01:25 补记） | 由 `tools/tmp/stage4-release/post_release.py` 从 GitHub release / actions API 抓取：`auto-release-3.0.0-beta.5.json`（1,319 B，SHA-256 `346257f20235f6fb9e6b9f4487a1c1112ffee527ddbcdd1937a5e718c3aa5452`）记录 tag `v3.0.0-beta.5` → `045e069565a5d0619175a2fc934d9dbd7155b3ee`、`checked_at` 2026-12-18T01:24:34+08:00、6 资产大小与 SHA-256、`warning_lines=3`、`prerelease=true`、`latest=v2.4.9`；`github-actions-rust-ci-045e069.json`（1,864 B，SHA-256 `8640ec98c489db8089c32fb054f81a553d385c39543ac2a4abe6b6c87c4996f9`）记录 `Rust CI` run `50112920633`（https://github.com/Blank2007/DroidExtend/actions/runs/50112920633）在 `045e069` 上 `conclusion=success`（2026-12-17T17:22:42Z–17:24:39Z，即 2026-12-18 01:22–01:24 +08；job「Rust baseline (fmt, clippy, test, xtask)」全部步骤 success） | 发布后补记（通过） |

**对第 1–5 节遗留疑点的最终处理**（以最终报告为准）：
- `real2-poweroff-marker-fail.json` 确系 `real2-poweroff-ok.json` 的误复制同名副本（701 B 完全相同），**不作为证据引用**；power-off 删标记失败的真实证据是 `real2-poweroff-marker-remove-fail.json`（ok=false、marker_removed=false、release.ok=true）。启动自愈写标记失败的真实证据是 `real2-selfheal-missing-dir.json` 与 `real2-selfheal-marker-dir.json`（ok=false、marker_written=false）。
- `real2-attach-owned*.json` 四个相同的失败快照（ok=false，rc=DISP_CHANGE_FAILED(-1)）是 **attach 兜底修复前的中间构建**，已被 `real2-attach-owned-fallback.json`（enable+prefer 经扩展拓扑成功）、`real2-attach-owned-mode-fix.json`（1600x900@120 精确命中）与 `real2-attach-missing-size.json`（2000x1200 缺尺寸映射 2160x1080@60）取代；同一底层失败在旧 Python `win_display.attach` 真机复现。最终验收口径是「owned attach 允许走扩展拓扑兜底并校验请求模式」。
- `real2-retarget-snap-warn.json` 取代旧 `real-retarget-1920x1080-custom.json`：Windows 将重叠请求 (100,50) 吸附到 (-1920,50)，最终版 JSON 明示 position_adjusted:true、requested 与实际 rect，并在日志/CLI 打印警告；旧版仅 changed:true 无警告，不再作为干净成功引用。
- 旧轮 `real-retarget-hz75-nearest.json` 与旧轮 `real-retarget-1920x1080-custom.json` 仅作历史对照；最终行为以 real2 为准。
- `real-detach.json` 0 B 为 SetDisplayConfig 声明错误导致 ACCESS_VIOLATION 的第一轮崩溃记录，保留作历史证据；修复后见 `real2-detach-owned.json`（ok=true, detached=true）与 `real-detach-after-fix.json`。
- `real2-hz0-usage.out/.err`：--hz 0 为用法错误 exit2，stdout JSON error「invalid --hz value 0 (expected a positive integer)」，stderr 空（契约明确化，见报告 §4.1 OBS）。
- `real2-retarget-hz75.json` 的 requested.hz=90 是「请求 75 → 就近选 90」后的生效请求；日志「1920x1080 没有 75 Hz，改用 90 Hz」记录原始意图，不矛盾。

> 补充（2026-12-18 01:16 发布前核对）：`verifier-report.md` 最终定稿为 96,860 B、SHA-256 `b6e4a0f2c12f029be41c06c82b93f6b71a8544b2ea283b5fa6a285f6c6466516`（§1.3 记的 16,862 B 是 00:29 写入中的快照，以定稿为准）；发布前目录共 95 个文件 / 522,382 B（`.json` 71、`.err` 12、`.out` 8、`.md` 2、`.txt` 2）。
>
> 发布后补记（2026-12-18 01:25）：`post_release.py` 追加 `auto-release-3.0.0-beta.5.json`（1,319 B）与 `github-actions-rust-ci-045e069.json`（1,864 B），目录最终共 **97 个文件**；发布提交 `045e069565a5d0619175a2fc934d9dbd7155b3ee`、tag `v3.0.0-beta.5`、`Rust CI` run `50112920633` success，详见 §1.4 对应行。`EVIDENCE-INDEX.md` 自身字节数随补记变化，不计入固定快照大小。

> 数值字段说明：原始 75 文件中没有 `SHA256` 字段、没有 `duration_ms` 字段、没有 `live_monitors` 字段。耗时只出现在：`real-baseline-status.json` 的 `ms:105`；日志文本 `real-reload-modes-2000x1200.json`「1.6 秒」、`real2-reload-modes-ok.json`「1.3 秒」；门禁 cargo `Finished ... in 2.88s` 和各 suite 的 finished 时间。活动显示器数量看 `summary.monitors`（1 或 2）或 `monitors` 数组长度。

## 2. 逐主题逐文件清单

### 2.1 基线 / 状态快照（11 个）

| 文件 | 场景 / 命令 | 关键结果（原值） | 判定 |
|---|---|---|---|
| real-baseline-status.json | `status`（rc/out/err/ms 包装，out 是 JSON 字符串） | rc=0，ms=105，err=""；out：ok=true，logs=[]，admin=true，bounds 0,0→2560,1600；summary: state=node, enabled=false, ours=0, monitors=1, scan_count=29, foreign=20；monitors=[DISPLAY1 NVIDIA RTX 5070 Laptop GPU id PCI\VEN_10DE&DEV_2D18&SUBSYS_605B1D05&REV_A1，2560x1600@300，Generic PnP Monitor，primary=true，(0,0)]；paths=1：idx0 active/available，adapter 00000000:0000DC8D，size [2560,1600]，hz 300.0，target NE160QDM-NZL，tech DISPLAYPORT_EMBEDDED；paths_error=null；vdd.enabled=false，state=node，adapter=null，files=true；node ROOT\DISPLAY\0001 hw Root\MttVDD problem=22 started=false status=Error | 通过（基线） |
| real-baseline-vdd-status.json | `vdd status` | ok=true，logs=[]；adapter=null，enabled=false，state=node，admin=true，files=true，foreign=20；node ROOT\DISPLAY\0001，hardware_ids [Root\MttVDD]，problem=22，started=false，status=Error | 通过（基线） |
| real-baseline-scan.json | `scan` | ok=true，logs=[]；count=29，ours=0，foreign=20；唯一 attached 行 DISPLAY1 NVIDIA 2560x1600@300 bpp=32 at (0,0) primary；20 个 foreign（GameViewer DISPLAY10–19、MuMu DISPLAY20–29）全 attached=false、current=null；无 ours 行 | 通过（基线） |
| real-after-enable-scan.json | `scan`（vdd enable 之后） | ok=true，logs=[]；count=30，ours=1，foreign=20；新增 ours 行 DISPLAY31：attached=false，desc Virtual Display Driver，id Root\MttVDD，monitor Generic PnP Monitor，current=null；唯一 attached 仍 DISPLAY1 2560x1600@300 | 通过 |
| real-after-extend-status.json | `status`（extend 后） | ok=true，logs=[]；bounds 0,0→4480,1600；summary: state=ready，monitors=2，ours=1，foreign=20，scan_count=30；monitors=DISPLAY1 2560x1600@300 + DISPLAY31 Virtual Display Driver 1920x1080@60 at (2560,0)→(4480,1080) non-primary；paths=2，idx1：source DISPLAY31，target VDD by MTT，adapter 00000000:031A0203，size [1920,1080]，hz 60.0，tech HDMI，active/available；paths_error=null；scan 中 DISPLAY31 attached=true current 1920x1080@60 at (2560,0) bpp=32；vdd.enabled=true，state=ready，files=true；adapter attached=true，flags=1，name DISPLAY31，id Root\MttVDD，modes DISPLAY31\Monitor0；node problem=0 started=true status=OK | 通过 |
| real2-status-now.json | `status`（第二轮空闲态） | 与 real-baseline-status.json 的 out 字符串字节级相同（13,509 B）；ok=true，logs=[]，state=node，enabled=false，adapter=null，ours=0，monitors=1，scan_count=29，foreign=20，bounds (0,0)-(2560,1600)，monitor DISPLAY1 2560x1600@300 primary，vdd node problem=22 started=false Error | 通过（第二轮空闲态） |
| real2-before-reload-status.json | `status`（reload 前，VDD ready） | ok=true，logs=[]；bounds (0,0)-(2560,1600)；summary: state=ready，monitors=1，ours=1，foreign=20，scan_count=30；monitors 仅 DISPLAY1 2560x1600@300 primary（VDD 尚未上桌面）；vdd.enabled=true，state=ready，adapter name DISPLAY37，attached=false，flags=0，desc Virtual Display Driver，modes DISPLAY37\Monitor0；node problem=0 started=true status=OK | 通过 |
| real2-after-extend-status.json | `status`（第二轮 extend 后） | ok=true，logs=[]；bounds 0,0→4480,1600；summary: state=ready，monitors=2，ours=1，foreign=20，scan_count=30；monitors=DISPLAY1 2560x1600@300 + DISPLAY39 Virtual Display Driver 1920x1080@60 at (2560,0)→(4480,1080)；paths=2，idx1 adapter 00000000:04290EEC，target VDD by MTT，size [1920,1080]，hz 60.0，tech HDMI，active/available；paths_error=null；vdd.enabled=true，state=ready，adapter attached=true，flags=1，name DISPLAY39，id Root\MttVDD；node problem=0 started=true status=OK | 通过 |
| real2-after-gates-status.json | `status`（归属 gate 用例之后） | 与 real2-status-now.json / real-baseline-status.out 字节相同：ok=true，logs=[]，state=node，enabled=false，adapter=null，ours=0，monitors=1，scan_count=29，foreign=20，bounds 2560x1600，node problem=22 Error | 通过（gate 拒绝后未扰动桌面） |
| real2-after-selfheal-status.json | `status`（self-heal 之后） | 同上字节相同：ok=true，state=node，enabled=false，adapter=null，ours=0，monitors=1，scan_count=29，foreign=20，bounds 2560x1600，node problem=22 Error | 通过 |
| real2-final-status.json | `status`（最终） | 同上字节相同：ok=true，logs=[]，state=node，enabled=false，adapter=null，ours=0，monitors=1，scan_count=29，foreign=20，bounds 2560x1600，node problem=22 Error started=false | 通过（最终回到干净空闲态） |

### 2.2 VDD 启停 / release（3 个）

| 文件 | 场景 / 命令 | 关键结果（原值） | 判定 |
|---|---|---|---|
| real-vdd-enable.json | `vdd enable` | ok=true，code=0，message=""；log 文本三行 `begin` / `ROOT\DISPLAY\0001\|OK` / `done`；status: enabled=true，state=ready，admin=true，files=true，foreign=20；adapter attached=false，flags=0，desc Virtual Display Driver，id Root\MttVDD，name DISPLAY31，primary=false，modes 含 DISPLAY31\Monitor0；node problem=0 started=true status=OK。**logs[0] 是乱码**：「铏氭嫙灞忓凡閲嶆柊鍚啓鐢」含 U+FFFD（UTF-8 被按 GBK 误读的形态，GBK 回编后前 6 字可复原为「虚拟屏已重新」，余下损坏；语义应为「虚拟屏已重新启用」，但原文已损，不能作为精确引用） | 通过（旧证据日志乱码；引文案用 real2） |
| real2-vdd-enable.json | `vdd enable` | ok=true，code=0，message=""；log 同上三行；logs=[「虚拟屏已重新启用」]；status: enabled=true，state=ready，admin=true，files=true，foreign=20；adapter attached=false，flags=0，name DISPLAY37（modes DISPLAY37\Monitor0），desc Virtual Display Driver，id Root\MttVDD，primary=false；node problem=0 started=true status=OK | 通过（最终引用版） |
| real-release-disable-fast.json | `release`（旧轮快速禁用节点） | ok=true；detached=[]；node_disabled=true；logs/notes 仅一行「虚拟显示器的设备节点已禁用，下次开机不会被启动。」（无 detached 对象） | 通过（旧轮） |

### 2.3 extend / mirror / retarget（15 个）

| 文件 | 场景 / 命令 | 关键结果（原值） | 判定 |
|---|---|---|---|
| real-after-extend-mirror.json | `mirror`（旧轮 extend 后） | ok=true，logs=[]，note=null；monitor=DISPLAY1，desc NVIDIA GeForce RTX 5070 Laptop GPU，id PCI\VEN_10DE&DEV_2D18&SUBSYS_605B1D05&REV_A1，monitor Generic PnP Monitor，primary=true，left=0 top=0 right=2560 bottom=1600，width=2560 height=1600 hz=300 | 通过（旧轮；新轮无 mirror 文件） |
| real-extend-1920x1080-60.json | `extend`，device DISPLAY31 | ok=true，node_restarted=false，mode [1920,1080,60]；rect left=2560 top=0 right=4480 bottom=1080 width=1920 height=1080 hz=60；logs/notes 6 行：虚拟显示器 DISPLAY31 → 「激活显示器 attach rc=-1」→「attach 未生效，改用扩展拓扑 rc=0」→「ChangeDisplaySettingsEx -> DISP_CHANGE_SUCCESSFUL (0)」→「拓展屏就绪: DISPLAY31 -> 1920x1080@60 at (2560,0)」→ 手机提示行 | 通过（经扩展拓扑回退） |
| real2-extend-right.json | `extend`，device DISPLAY39 | ok=true，node_restarted=false，mode [1920,1080,60]；rect left=2560 top=0 right=4480 bottom=1080 width=1920 height=1080 hz=60；logs/notes 6 行：DISPLAY39 →「激活显示器 attach rc=-1」→「attach 未生效，改用扩展拓扑 rc=0」→「模式与位置都没变，跳过 ChangeDisplaySettingsEx」→「拓展屏就绪: DISPLAY39 -> 1920x1080@60 at (2560,0)」→ 手机提示行 | 通过（经扩展拓扑回退；最终引用版） |
| real-retarget-1600x900-left.json | `retarget` DISPLAY31 → 1600x900@60 左 (-1600,0) | ok=true，changed=true，unchanged=false；rect left=-1600 top=0 right=0 bottom=900 width=1600 height=900 hz=60；日志：请求 (-1600,0)，DISP_CHANGE_SUCCESSFUL (0)，实际 1600x900@60 at (-1600,0) | 通过（仅旧轮） |
| real-retarget-1920x1080-custom.json | `retarget` DISPLAY31 → 1920x1080@60 请求 (100,50) | ok=true，changed=true，unchanged=false；日志仅 3 行（请求 (100,50) / DISP_CHANGE_SUCCESSFUL (0) / 实际 (-1920,50)）；rect left=-1920 top=50 right=0 bottom=1130 width=1920 height=1080 hz=60；**无 applied、position_adjusted、requested、无警告**——Windows 把位置吸附到左边界仍静默 ok=true | 通过（旧轮缺陷版：静默 snap；被 real2-retarget-snap-warn.json 取代，不得引为最终行为） |
| real-retarget-missing-2000x1200.json | `retarget` DISPLAY31 → 2000x1200（驱动模式表原先没有） | ok=true，changed=false，unchanged=false；rect 仍为 left=-1920 top=50 right=0 bottom=1130 1920x1080@60；logs 2 行：「驱动模式表里原本没有 2000x1200，已经写进去了。现在这张表里有：1280x720、1600x900、1920x1080、1920x1200、2160x1080、2400x1080、2560x1440、2560x1600」；「显示模式未更改：驱动还没读过这个尺寸。点「停止」再「开始投屏」，程序会自动重启一次驱动把它用上（约 4–7 秒）」 | 通过（预期未生效：新尺寸已写入，待重启驱动；后续 real-reload-modes 与 after-reload 成功） |
| real-retarget-after-reload-2000x1200.json | `retarget` DISPLAY32 → 2000x1200@60 at (2560,0)（reload-modes 之后） | ok=true，changed=true，unchanged=false；rect left=2560 top=0 right=4560 bottom=1200 width=2000 height=1200 hz=60；日志：请求 (2560,0)，DISP_CHANGE_SUCCESSFUL (0)，实际 2000x1200@60 at (2560,0) | 通过（仅旧轮；新轮无同名复验） |
| real-retarget-1600x900-120-below.json | `retarget` DISPLAY32 → 1600x900@120 below (0,1600) | ok=true，changed=true，unchanged=false；rect left=0 top=1600 right=1600 bottom=2500 width=1600 height=900 hz=120；DISP_CHANGE_SUCCESSFUL (0)，实际 (0,1600) | 通过（仅旧轮） |
| real-retarget-1600x900-120-above.json | `retarget` DISPLAY32 → 1600x900@120 above (0,-900) | ok=true，changed=true，unchanged=false；rect left=0 top=-900 right=1600 bottom=0 width=1600 height=900 hz=120；DISP_CHANGE_SUCCESSFUL (0)，实际 (0,-900) | 通过（仅旧轮） |
| real-retarget-1920x1080-custom-nonoverlap.json | `retarget` DISPLAY32 → 1920x1080@60 at (2560,100) 非重叠 | ok=true，changed=true，unchanged=false；rect left=2560 top=100 right=4480 bottom=1180 width=1920 height=1080 hz=60；实际 (2560,100) | 通过（仅旧轮；新轮 nonoverlap 用 (2560,100) 同位置） |
| real-retarget-hz75-nearest.json | `retarget` DISPLAY32 → 1920x1080@75（最近档） | ok=true，changed=true，unchanged=false；logs 4 行：「  1920x1080 没有 75 Hz，改用 90 Hz」→请求 90 at (2560,0)→DISP_CHANGE_SUCCESSFUL (0)→实际 1920x1080@90 at (2560,0)；rect left=2560 top=0 right=4480 bottom=1080 width=1920 height=1080 hz=90 | 通过（75→90 最近档，有提示） |
| real2-retarget-idempotent.json | `retarget` DISPLAY39 → 1920x1080@60 at (2560,0) 重复同值 | ok=true，applied=true，changed=false，unchanged=true，position_adjusted=false；requested {width:1920,height:1080,hz:60,left:2560,top:0}；rect 同请求 1920x1080@60 at (2560,0)；logs/notes=[「显示模式没变，无需切换」] | 通过（幂等） |
| real2-retarget-snap-warn.json | `retarget` DISPLAY39 → 1920x1080@60 请求 (100,50)（Windows 吸附） | ok=true，**applied=false，changed=true，unchanged=false，position_adjusted=true**；requested {width:1920,height:1080,hz:60,left:100,top:50}；rect left=-1920 top=50 right=0 bottom=1130 width=1920 height=1080 hz=60；logs/notes 4 行：请求 (100,50)→DISP_CHANGE_SUCCESSFUL (0)→实际 (-1920,50)→「注意：Windows 把虚拟屏位置调整为 (-1920,50)（请求的是 (100,50)）；位置与请求不同，沿用 Windows 的实际位置。」 | 通过（带显式警告；取代旧 real-retarget-1920x1080-custom.json） |
| real2-retarget-nonoverlap.json | `retarget` DISPLAY39 → 1920x1080@60 at (2560,100) | ok=true，applied=true，changed=true，unchanged=false，position_adjusted=false；requested {width:1920,height:1080,hz:60,left:2560,top:100}；rect left=2560 top=100 right=4480 bottom=1180 width=1920 height=1080 hz=60；DISP_CHANGE_SUCCESSFUL (0)，实际 (2560,100) | 通过 |
| real2-retarget-hz75.json | `retarget` DISPLAY39 → 1920x1080@75（最近档） | ok=true，applied=true，changed=true，unchanged=false，position_adjusted=false；requested {width:1920,height:1080,**hz:90**,left:2560,top:0}；rect left=2560 top=0 right=4480 bottom=1080 width=1920 height=1080 hz=90；logs 同上：没有 75 Hz 改用 90 Hz，实际 1920x1080@90 at (2560,0) | 通过（75→90；requested.hz 记录的是生效档 90，不是 75） |


### 2.4 attach / detach / stop（14 个）

| 文件 | 场景 / 命令 | 关键结果（原值） | 判定 |
|---|---|---|---|
| real2-attach-missing-size.json | `attach` DISPLAY40，enable=true，prefer 2000x1200@60（该尺寸缺失） | ok=true，logs=[]，prefer=[2000,1200,60]；rect left=2560 top=0 right=4720 bottom=1080 width=2160 height=1080 hz=60（首选 2000x1200 不存在，回落到 2160x1080@60，位置 (2560,0)） | 通过（带回落，不是 2000x1200） |
| real2-attach-missing-size.err | 同上 stderr | 0 字节空 | 通过（无 stderr） |
| real2-attach-owned.json | `attach` DISPLAY39（自有虚拟屏，直接挂载） | ok=false，logs=[]；error=「display: 激活显示器 \\.\DISPLAY39 失败（ChangeDisplaySettingsEx rc=DISP_CHANGE_FAILED (-1)）」；user_message=「显示操作失败：display: 激活显示器 \\.\DISPLAY39 失败（ChangeDisplaySettingsEx rc=DISP_CHANGE_FAILED (-1)）」 | **失败**（第二轮真实失败输出，非预期用例） |
| real2-attach-owned-2000.json | 同上（DISPLAY39 以 2000 档 attach） | 与 real2-attach-owned.json 字节完全相同（353 B）：ok=false，同一 error / user_message | **失败**（同上，重复快照） |
| real2-attach-owned-stored.json | 同上（DISPLAY39 用已存模式 attach） | 与 real2-attach-owned.json 字节完全相同（353 B）：ok=false，同一 error / user_message | **失败**（同上，重复快照） |
| real2-attach-owned-after-extend.json | 同上（DISPLAY39 extend 之后再次 attach） | 与 real2-attach-owned.json 字节完全相同（353 B）：ok=false，同一 error / user_message | **失败**（同上，重复快照） |
| real2-attach-owned-fallback.json | `attach` DISPLAY39，enable=true，prefer [1920,1080,60] | ok=true，logs=[]，prefer=[1920,1080,60]；rect left=2560 top=0 right=4480 bottom=1080 width=1920 height=1080 hz=60 | 通过（带 enable/prefer 的回退路径） |
| real2-attach-owned-mode-fix.json | `attach` DISPLAY40，enable=true，prefer [1600,900,120] | ok=true，logs=[]，prefer=[1600,900,120]；rect left=2560 top=0 right=4160 bottom=900 width=1600 height=900 hz=120 | 通过 |
| real2-attach-owned-mode-fix.err | 同上 stderr | 0 字节空 | 通过（无 stderr） |
| real2-detach-owned.json | `detach` DISPLAY39（自有） | {command:detach, detached:true, device:DISPLAY39, logs:[], ok:true} | 通过（取代旧 real-detach.json） |
| real2-detach-owned-after-extend.json | `detach` DISPLAY39（extend 后） | 与 real2-detach-owned.json 字节完全相同（106 B）：detached=true，ok=true | 通过（最终轮 detach 正常） |
| real-detach.json | 旧轮早期 `detach` | **0 字节空文件**，无 JSON、无输出可解析；对应第一轮 detach 崩溃/失败 | **失败（旧证据，已被 real2-detach-owned*.json 的 ok=true 取代；不要当现存缺陷）** |
| real-detach-after-fix.json | 旧轮修复后 `detach` DISPLAY32 | ok=true，detached=true，device DISPLAY32，logs=[]（第一轮中途修复记录，不是最终轮） | 通过（旧轮修复后；最终引用 real2） |
| real-stop.json | `stop`（旧轮） | ok=true；detached=[DISPLAY32]；node_disabled=false；logs/notes 2 行：「桌面上挂着 1 块虚拟屏：\\.\DISPLAY32」「已关闭残留的虚拟屏 \\.\DISPLAY32」 | 通过（仅旧轮；新轮无 stop 文件） |

### 2.5 归属 gate（10 个 = 5 对 .out/.err）

统一拒绝文案模板（各用例把 `<device>` `<cmd>` 替换；`.out` 的 `error` 为下一行，`user_message` 为「显示操作失败：」+ error，`.out` 还有 `logs: []`、`ok: false`）：`display: 拒绝操作 <device>：它不是本程序（MttVDD）的虚拟显示器（或不存在）。<cmd> 只允许操作本程序自己的虚拟屏，不会动物理屏或其他软件的虚拟屏。`；`.err` 与 `.out.error` 同一行文本加换行（无 JSON、无 user_message 前缀）。5 个 `.out` 均 pretty JSON + 末尾换行、字段 command/device/error/logs/ok/user_message；均无显式 rc 字段。

| 文件 | 场景 / 命令 | 关键结果（原值） | 判定 |
|---|---|---|---|
| real2-gate-attach-foreign.out | `attach` 目标 DISPLAY10（GameViewer 第三方虚拟屏） | ok=false，logs=[]；error 按模板 <cmd>=attach、<device>=DISPLAY10；user_message 带「显示操作失败：」前缀 | 预期失败（gate 正确拒绝） |
| real2-gate-attach-foreign.err | 同上 stderr | 单行 `display: 拒绝操作 \\.\DISPLAY10：...attach 只允许...`（208 B，文本同 .out.error） | 预期失败（gate 正确拒绝） |
| real2-gate-attach-missing.out | `attach` 目标 DISPLAY999（不存在） | ok=false，logs=[]；error 按模板 attach / DISPLAY999（同一文案含「（或不存在）」）；user_message 带前缀 | 预期失败（gate 正确拒绝） |
| real2-gate-attach-missing.err | 同上 stderr | 单行 `display: 拒绝操作 \\.\DISPLAY999：...attach 只允许...`（209 B） | 预期失败 |
| real2-gate-attach-physical.out | `attach` 目标 DISPLAY1（NVIDIA 物理主屏） | ok=false，logs=[]；error 按模板 attach / DISPLAY1；user_message 带前缀 | 预期失败（gate 正确拒绝） |
| real2-gate-attach-physical.err | 同上 stderr | 单行 `display: 拒绝操作 \\.\DISPLAY1：...attach 只允许...`（207 B） | 预期失败 |
| real2-gate-detach-foreign.out | `detach` 目标 DISPLAY10（GameViewer 第三方） | ok=false，logs=[]；error 按模板 detach / DISPLAY10；user_message 带前缀 | 预期失败（gate 正确拒绝） |
| real2-gate-detach-foreign.err | 同上 stderr | 单行 `display: 拒绝操作 \\.\DISPLAY10：...detach 只允许...`（208 B） | 预期失败 |
| real2-gate-retarget-physical.out | `retarget` 目标 DISPLAY1（NVIDIA 物理主屏） | ok=false，logs=[]；error 按模板 retarget / DISPLAY1；user_message 带前缀 | 预期失败（gate 正确拒绝） |
| real2-gate-retarget-physical.err | 同上 stderr | 单行 `display: 拒绝操作 \\.\DISPLAY1：...retarget 只允许...`（209 B） | 预期失败 |

### 2.6 self-heal / power-off（10 个）

| 文件 | 场景 / 命令 | 关键结果（原值） | 判定 |
|---|---|---|---|
| real-self-heal-clean.json | `self-heal`（旧轮，无残留） | ok=true，dirty=false，logs=[]，notes=[]，release=null，node_restarted=false（旧字段集无 marker_*） | 通过（旧轮） |
| real-self-heal-dirty.json | `self-heal`（旧轮，带残留 DISPLAY33） | ok=true，dirty=true，node_restarted=false；release {detached:[DISPLAY33], node_disabled:true, ok:true}；logs/notes 5 行：「上次没有正常退出（重启、崩溃，或者被任务管理器结束了），先收拾残留。」「桌面上挂着 1 块虚拟屏：\\.\DISPLAY33」「已关闭残留的虚拟屏 \\.\DISPLAY33」「虚拟显示器的设备节点已禁用，下次开机不会被启动。」「残留收拾完了。」 | 通过（旧轮） |
| real2-selfheal-clean.json | `self-heal`（新轮干净目录） | ok=true，dirty=false，logs=[]，notes=[]，release=null；marker_written=true，marker_removed=null，node_restart_attempted=false，node_restarted=false | 通过（最终） |
| real2-selfheal-dirty.json | `self-heal`（新轮 dirty，残留 DISPLAY39） | ok=true，dirty=true，logs/notes 5 行同旧轮（设备改 DISPLAY39）；release {detached:[DISPLAY39], node_disabled:true, ok:true}；marker_written=true，marker_removed=null，node_restart_attempted=false，node_restarted=false | 通过（最终） |
| real2-selfheal-marker-dir.json | `self-heal`（故障注入：运行标记路径被目录占用） | ok=false，dirty=false，logs/notes=[「写运行标记失败: 拒绝访问。 (os error 5)」]；marker_written=false，marker_removed=null，node_restart_attempted=false，node_restarted=false，release=null | 预期失败（负向：报错可读、未崩溃） |
| real2-selfheal-missing-dir.json | `self-heal`（负向：数据目录不存在） | ok=false，dirty=false，logs/notes=[「写运行标记失败: 系统找不到指定的路径。 (os error 3)」]；marker_written=false，marker_removed=null，node_restart_attempted=false，node_restarted=false，release=null | 预期失败（负向） |
| real-power-off.json | `power-off`（旧轮，dirty=false，残留 DISPLAY34） | ok=true，dirty=false，node_restarted=false；logs/notes 4 行：「桌面上挂着 1 块虚拟屏：\\.\DISPLAY34」「已关闭残留的虚拟屏 \\.\DISPLAY34」「虚拟显示器的设备节点已禁用，下次开机不会被启动。」「关机前已经把虚拟屏摘下来、设备节点也禁用了。」；release {detached:[DISPLAY34], node_disabled:true, ok:true}；旧证据无 marker_* 字段 | 通过（旧轮） |
| real2-poweroff-ok.json | `power-off`（新轮，dirty=false，无残留屏） | ok=true，dirty=false，marker_removed=true，marker_written=null，node_restart_attempted=false，node_restarted=false；logs/notes=[「虚拟显示器的设备节点已禁用，下次开机不会被启动。」「关机前已经把虚拟屏摘下来、设备节点也禁用了。」]；release {detached:[], node_disabled:true, notes:[第1行], ok:true} | 通过（最终） |
| real2-poweroff-marker-fail.json | 名为 marker-fail 的 `power-off` 场景 | **与 real2-poweroff-ok.json 字节完全相同（701 B）**：ok=true，dirty=false，marker_removed=true，marker_written=null，logs 2 行同 ok，release.ok=true；无任何 marker 失败信息 | ⚠ **证据不一致/疑似误复制**：名不副实，不能当作 marker 写入失败证据；按语义仅是通过 |
| real2-poweroff-marker-remove-fail.json | `power-off`（故障注入：删除运行标记失败） | ok=false，dirty=false，marker_removed=false，marker_written=null，node_restart_attempted=false，node_restarted=false；logs/notes 3 行：ok 的 2 行 + 「运行标记没能删除，下次启动会再检查一遍。」；release {detached:[], node_disabled:true, notes:[第1行], ok:true}（关机释放本体仍成功，只有清标记报 ok:false） | 预期失败（故障注入；注意 release.ok=true 而顶层 ok=false） |


### 2.7 fix-display（4 个）

| 文件 | 场景 / 命令 | 关键结果（原值） | 判定 |
|---|---|---|---|
| real-fix-display.json | `fix-display`（旧轮，残留 DISPLAY35） | code=0，ok=true，running=false；logs 4 行：「开始修复屏幕（摘掉残留的虚拟屏并禁用设备节点）。」「桌面上挂着 1 块虚拟屏：\\.\DISPLAY35」「已关闭残留的虚拟屏 \\.\DISPLAY35」「虚拟显示器的设备节点已禁用，下次开机不会被启动。」；release {detached:[DISPLAY35], node_disabled:true, ok:true, notes=后3行}；message 含额外提示「现在桌面应该已经回到一块屏。如果画面还停在「扩展」模式，按 Win+P，选「仅电脑屏幕」。」及「下次点「开始投屏」会自动重新启用虚拟显示器。」 | 通过（旧轮） |
| real-fix-display-badarg.json | `fix-display --bogus`（未知参数） | ok=false；error=user_message=「unknown option --bogus」（无 rc/code 字段） | 预期失败（参数校验） |
| real2-fix-display.json | `fix-display`（新轮，残留 DISPLAY40） | code=0，ok=true，running=false；logs 4 行同旧结构（设备 DISPLAY40）；release {detached:[DISPLAY40], node_disabled:true, ok:true, notes=后3行}；message 同旧轮全文（对应 DISPLAY40） | 通过（最终） |
| real2-fix-display.err | 同上 stderr（235 B 纯文本，非 JSON） | 4 行 + 尾部空行（第 1 行开始修复提示 + 3 条日志：DISPLAY40 挂着→已关闭→节点已禁用）；是进度文案走 stderr，不是报错 | 通过（与 .json 对应用例的 stderr） |

### 2.8 XML CLI（1 个）

| 文件 | 场景 / 命令 | 关键结果（原值） | 判定 |
|---|---|---|---|
| real2-xml-restored.json | `xml show`（恢复后的 vdd_settings.xml） | ok=true，logs=[]；action=show，command=xml，declared_count=1，path=C:\VirtualDisplayDriver\vdd_settings.xml，max_target_modes=90，rates_per_row=5，refresh_rates=[30,60,90,120,144]，target_mode_count=60，room=6；resolutions 12 行：[1280,720]、[1600,900]、[1920,1080]、[1920,1200]、[2160,1080]、[2400,1080]、[2560,1440]、[2560,1600]、[2560,1700]、[3200,1440]、[3200,2136]、[3840,2160]。核验：12×5=60；90−60=30，每行 5 率→room=6 行；declared_count=1 | 通过（XML 已恢复；旧轮无 XML 证据） |

### 2.9 reload-modes（3 个）

| 文件 | 场景 / 命令 | 关键结果（原值） | 判定 |
|---|---|---|---|
| real-reload-modes-2000x1200.json | `vdd reload-modes`，display DISPLAY32，want [2000,1200]（旧轮） | ok=true；logs=[「设备已重启」「驱动已重启，现在真的能给出 2000x1200（1.6 秒）」]；status enabled=true，state=ready，admin=true，files=true；adapter attached=true，flags=1，name DISPLAY32，modes [DISPLAY32\Monitor0]；node problem=0 OK | 通过（旧轮；耗时 1.6 秒） |
| real2-reload-modes-ok.json | `vdd reload-modes`，display DISPLAY38，want [2000,1200]（新轮） | ok=true；logs=[「设备已重启」「驱动已重启，现在真的能给出 2000x1200（1.3 秒）」]；status enabled=true，state=ready，admin=true，files=true；adapter attached=false，flags=0，name DISPLAY38，modes [DISPLAY38\Monitor0]；node problem=0 OK | 通过（最终；耗时 1.3 秒） |
| real2-reload-modes-timeout.json | `vdd reload-modes`，display DISPLAY39，want [1,1]（负向：等不到 1x1 模式） | ok=false；logs=[「设备已重启」「驱动重启未确认成功：\\.\DISPLAY39 仍没有 1x1（模式表可能还没重新读取）」]；status enabled=true，state=ready，admin=true，files=true；adapter attached=false，flags=0，name DISPLAY39，modes [DISPLAY39\Monitor0]；node problem=0 OK | 预期失败（负向超时确认；ok:false 符合预期） |

### 2.10 帮助 / 用法 / 校验（3 个）

| 文件 | 场景 / 命令 | 关键结果（原值） | 判定 |
|---|---|---|---|
| real2-hz0-usage.out | `display retarget ... --hz 0 --json`（用法错误） | 155 B pretty JSON：{error:「invalid --hz value 0 (expected a positive integer)」, ok:false, user_message:「invalid --hz value 0 (expected a positive integer)」}；无 logs；无 rc | 预期失败（用法校验，正整数） |
| real2-hz0-usage.err | 同上 stderr | 0 字节空 | 预期失败（JSON 模式只走 stdout） |
| real-topology-validate-after-enable.json | `topology validate`（vdd enable 之后，旧轮） | {action:「validate」, command:「topology」, logs:[], ok:true, rc:0} | 通过（当时 VDD ready；VDD 禁用基线下 rc 可能非 0，属环境相关） |

### 2.11 门禁（1 个）

| 文件 | 场景 / 命令 | 关键结果（原值） | 判定 |
|---|---|---|---|
| gates-rust-prebump.txt | Lead 的 Rust 门禁（版本 bump 前）：`cargo test --workspace --offline 2>&1 \| Tee-Object ...`（前有 `$env:TEMP \| Out-Null`，命令在日志开头被截断） | 139,490 B，**UTF-16LE BOM（FF FE）**，正确解码 1,190 行 / 69,744 字符；34 条 `test result` 全部 ok，合计 **963 passed / 0 failed / 0 ignored / 0 measured / 0 filtered out**；`Finished test profile ... in 2.88s`；24 个 bin 目标 + 10 个 doc-test（均 0 tests）；无 clippy/fmt 记录、无 SHA256、无 warning/panic | 通过（但仅 cargo test，非全套门禁；含 PowerShell stderr 伪报） |

门禁细节（gates-rust-prebump.txt）：

- 开头 20 行是 PowerShell 把 cargo 写向 stderr 的编译进度包成 `NativeCommandError` 的记录（`Compiling dx-display v3.0.0-beta.4 ...`、`FullyQualifiedErrorId : NativeCommandError`），是采集伪影，不是测试失败；之后测试全绿。
- 24 个 bin 目标：dx-app lib 76（0.31s）、dx-app main 0、stage3_cli 9（0.53s）、stage4_cli 10（0.31s）；dx-core lib 132（0.12s）、stage1_contract 48（0.16s）；dx-device lib 252（0.98s）、stage2_contract 74（1.16s）；dx-display lib 66（0.01s）；dx-input 3；dx-media 3；dx-protocol lib 3、stage3_contract 53（0.02s）、vectors_clock 18、vectors_touch 20、vectors_uplink 8、vectors_video 9；dx-session lib 75（0.10s）、server_loopback 17（1.33s）、session_behavior 6（2.09s）、stage3_contract 59（1.73s）；dx-shell 3；dx-update 3；xtask main 16。10 个 doc-test 目标全部 0 passed：dx_app/dx_core/dx_device/dx_display/dx_input/dx_media/dx_protocol/dx_session/dx_shell/dx_update。23 个非零套件，11 个 0-test 目标（含 dx-app main）；963 = 各 suite 之和。
- 日志中多条 `Running ...exe` 行在 119 字符处被截断（缺右括号/尾部），crate 归属按路径内 dx-* 目录判定；xtask 为 `target\debug\build\xtask` 的 src\main.rs 16 passed。没有单独的 fmt/clippy 行，文件名 prebump 仅说明跑在版本 bump 之前。


## 3. real-*（第一轮）→ real2-*（第二轮/最终）取代关系

| 旧证据（real-*） | 旧结论 / 风险 | 取代或对应的 real2-*（最终引用） | 差异要点 |
|---|---|---|---|
| real-detach.json（0 B） | 第一轮 detach 崩溃/失败，无 JSON | real2-detach-owned.json、real2-detach-owned-after-extend.json（均 ok=true, detached=true, DISPLAY39） | 旧失败已被修复，**不得再引为现存缺陷**；real-detach-after-fix.json 只是第一轮中途修复；最终引用 real2 两条。 |
| real-retarget-1920x1080-custom.json | ok=true, changed=true，请求 (100,50) 被 Windows 落到 (-1920,50) 却静默成功 | real2-retarget-snap-warn.json | 两者最终 rect 都是 (-1920,50)→(0,1130) 1920x1080@60；旧版无 applied/requested/position_adjusted/无警告；新版 applied=false、position_adjusted=true、changed=true、ok=true 并输出「注意：Windows 把虚拟屏位置调整为 (-1920,50)（请求的是 (100,50)）；位置与请求不同，沿用 Windows 的实际位置。」→ 新版是显式警告的非完全应用，不能把旧版当干净成功。 |
| real-vdd-enable.json | ok=true, code=0，但 logs[0] 乱码 | real2-vdd-enable.json | 新版 logs=[「虚拟屏已重新启用」]；设备 DISPLAY31→DISPLAY37；status 均 ready/enabled=true/problem=0。旧日志不能精确引用。 |
| real-extend-1920x1080-60.json | ok=true，策略 attach rc=-1 → 扩展拓扑 rc=0，然后 ChangeDisplaySettingsEx -> DISP_CHANGE_SUCCESSFUL (0) | real2-extend-right.json | 新版同样 attach rc=-1 → 拓扑 rc=0，但「模式与位置都没变，跳过 ChangeDisplaySettingsEx」；两者 rect 相同 1920x1080@60 at (2560,0)；最终引用 real2。 |
| real-retarget-hz75-nearest.json | ok=true, changed=true，75→90 Hz | real2-retarget-hz75.json | 新版增加 applied=true、requested（hz=90）、position_adjusted=false；日志与 rect 相同。 |
| real-retarget-1920x1080-custom-nonoverlap.json | ok=true, changed=true, rect (2560,100)→(4480,1180) | real2-retarget-nonoverlap.json | 新版增加 applied=true、requested、position_adjusted=false；结果一致。 |
| real-fix-display.json | ok=true, code=0，DISPLAY35 被关闭+节点禁用 | real2-fix-display.json + real2-fix-display.err | 新版设备 DISPLAY40；多出 .err（纯文本进度）；字段 code/ok/running/release 一致。 |
| real-power-off.json | ok=true, dirty=false，detached DISPLAY34，release.ok=true | real2-poweroff-ok.json | 新版 detached=[]（无残留屏），并新增 marker_removed=true、marker_written=null、node_restart_attempted=false；语义一致。 |
| real-self-heal-dirty.json / real-self-heal-clean.json | 旧轮 ok=true，dirty/residual DISPLAY33 | real2-selfheal-dirty.json / real2-selfheal-clean.json | 新版新增 marker_written=true、marker_removed=null、node_restart_attempted=false；dirty 设备 DISPLAY33→DISPLAY39。 |
| real-after-extend-status.json / real-after-enable-scan.json 等 | 旧轮 ready、DISPLAY31，path adapter 00000000:031A0203 | real2-after-extend-status.json / real2-before-reload-status.json 等 | 新轮 adapter 00000000:04290EEC、DISPLAY39；别混用 DISPLAY 编号与 adapter id。 |
| real-reload-modes-2000x1200.json | 旧轮 ok=true，1.6 秒，adapter attached=true flags=1 DISPLAY32 | real2-reload-modes-ok.json（+负向 real2-reload-modes-timeout.json） | 新轮 ok=true，1.3 秒，adapter attached=false flags=0 DISPLAY38；另有超时负向。 |
| **无 real2 复验，只有旧轮证据** | real-stop.json、real-release-disable-fast.json、real-after-extend-mirror.json、real-after-enable-scan.json、real-baseline-scan.json、real-retarget-1600x900-left/-above/-below、real-retarget-after-reload-2000x1200.json、real-reload-modes-2000x1200.json | — | 这些第一轮 ok=true 项没有被 real2 同名重测（新轮 final-status 间接覆盖状态）；报告引用时应标「第一轮证据」，不能写成第二轮复验。新轮也没有 stop、release、mirror、`retarget missing→reload→after-reload 2000x1200` 的完整重放。 |
| **旧轮无对应文件** | — | 归属 gate 5 对、real2-xml-restored、real2-hz0-usage、real2-attach-missing-size/owned-*、real2-retarget-idempotent/snap-warn、real2-selfheal-marker-dir/missing-dir、poweroff marker 用例、gates-rust-prebump | 第一轮未留这些证据；不能声称第一轮已测过归属 gate/XML/usage。 |

## 4. 失败 / 预期失败 / 带条件通过

### 4.1 真实失败（ok:false 且非负向；需 lead 判定是否为已知限制）

- **四个同字节文件** `real2-attach-owned.json`、`real2-attach-owned-2000.json`、`real2-attach-owned-stored.json`、`real2-attach-owned-after-extend.json`（各 353 B）：命令 attach，device DISPLAY39，ok=false，error 原文「display: 激活显示器 \\.\DISPLAY39 失败（ChangeDisplaySettingsEx rc=DISP_CHANGE_FAILED (-1)）」，logs=[]。它们是第二轮真实失败输出，之后没有被同名重测为 ok:true；后续成功的是 `real2-attach-owned-fallback.json`（enable=true + prefer 1920x1080@60 → ok=true）、`real2-attach-owned-mode-fix.json`（DISPLAY40 enable=true prefer 1600x900@120 → ok=true）以及 `real2-extend-right.json`（attach rc=-1 → 扩展拓扑 rc=0 回退）。结论：证据只支持「直接 attach 自有 DISPLAY39 失败，走 enable/prefer 或 extend 拓扑回退成功」，若验收要求直接 attach 成功，这是未闭合缺口；不要写成 attach 全面通过。
- **旧证据已修复，不是现存失败**：`real-detach.json`（0 B，第一轮 detach 崩溃）；`real-detach-after-fix.json` 与两条 real2 detach 证明已恢复。
- 不是失败但容易被误读为失败：`real2-fix-display.err` 是进度文本（stderr 非空≠失败）；`gates-rust-prebump.txt` 开头 `NativeCommandError` 是 PowerShell 采集伪影，实际 963 passed / 0 failed；`real2-poweroff-marker-remove-fail.json`、`real2-selfheal-*-dir`、`real2-reload-modes-timeout.json`、`real2-hz0-usage.out`、`real-fix-display-badarg.json` 及 gate 均为预期 ok:false。

### 4.2 预期失败（负向 / 故障注入 / 用法校验 / 归属拒绝）

| 场景 | 文件（数量） | 预期结果（实际值） |
|---|---|---|
| fix-display 未知选项 | real-fix-display-badarg.json（1） | ok=false，error=user_message=「unknown option --bogus」 |
| --hz 0 用法错误 | real2-hz0-usage.out + real2-hz0-usage.err（2） | ok=false，「invalid --hz value 0 (expected a positive integer)」；stderr 空 |
| reload-modes 超时确认 | real2-reload-modes-timeout.json（1） | ok=false，want [1,1]，「驱动重启未确认成功：\\.\DISPLAY39 仍没有 1x1（模式表可能还没重新读取）」 |
| self-heal 运行标记写入：路径被目录占用 | real2-selfheal-marker-dir.json（1） | ok=false，marker_written=false，「写运行标记失败: 拒绝访问。 (os error 5)」 |
| self-heal 运行标记写入：目录不存在 | real2-selfheal-missing-dir.json（1） | ok=false，marker_written=false，「写运行标记失败: 系统找不到指定的路径。 (os error 3)」 |
| power-off 删除运行标记失败（故障注入） | real2-poweroff-marker-remove-fail.json（1） | ok=false，marker_removed=false，release.ok=true；日志「运行标记没能删除，下次启动会再检查一遍。」 |
| 归属 gate：attach 第三方 DISPLAY10 | real2-gate-attach-foreign.out + .err（2） | ok=false，拒绝操作 DISPLAY10，attach 只允许… |
| 归属 gate：attach 不存在 DISPLAY999 | real2-gate-attach-missing.out + .err（2） | ok=false，拒绝操作 DISPLAY999，attach 只允许… |
| 归属 gate：attach 物理 DISPLAY1 | real2-gate-attach-physical.out + .err（2） | ok=false，拒绝操作 DISPLAY1，attach 只允许… |
| 归属 gate：detach 第三方 DISPLAY10 | real2-gate-detach-foreign.out + .err（2） | ok=false，拒绝操作 DISPLAY10，detach 只允许… |
| 归属 gate：retarget 物理 DISPLAY1 | real2-gate-retarget-physical.out + .err（2） | ok=false，拒绝操作 DISPLAY1，retarget 只允许… |

小计：预期失败 **6 个非 gate 场景 + 5 个 gate 场景 = 11 个场景 / 17 个文件**（含 0 B 的 real2-hz0-usage.err 与 5 个 gate .err；不含仅名字暗示失败的 real2-poweroff-marker-fail.json）。真实失败 5 个文件（4 个新轮 attach-owned 同字节 + 1 个旧轮空文件，其中旧轮已被取代）。

### 4.3 ok:true 但必须带限定的通过项

- `real-retarget-missing-2000x1200.json`：ok=true 但 changed=false / unchanged=false，未生效（写入了模式表，需重启驱动）；后续 `real-reload-modes-2000x1200.json` + `real-retarget-after-reload-2000x1200.json` 证明流程可成。
- `real2-retarget-snap-warn.json`：ok=true 但 applied=false、position_adjusted=true（Windows 吸附位置，沿用实际位置）。
- `real2-attach-missing-size.json`：ok=true 但 prefer 2000x1200@60 实际回落为 2160x1080@60（rect 2560,0→4720,1080）；`real2-attach-owned-fallback.json`、`real2-attach-owned-mode-fix.json` 是 enable/prefer 回退路径成功；`real-extend-1920x1080-60.json` / `real2-extend-right.json` 是 attach rc=-1 后扩展拓扑回退成功。
- `real-retarget-hz75-nearest.json` / `real2-retarget-hz75.json`：请求 75 Hz 无此档，改用 90 Hz（日志明示）。real2 的 requested.hz 字段是 90 而非 75。
- `real-topology-validate-after-enable.json`：ok=true rc=0 仅在 VDD enable 后；VDD 禁用基线下该命令的 rc 非 0（验证员报告记录 rc=5/31），不要写成恒为 0。
- `real-vdd-enable.json` 的乱码 logs、`real-detach-after-fix.json` 的第一轮中途修复：只作历史，最终文案/结论用 real2。


## 5. 不一致、缺失与需 lead 注意的缺口

1. **real2-retarget-snap-warn.json 与 real-retarget-1920x1080-custom.json 的关键差异（最重要）**：两者设备/请求/实际 rect 等价（请求 1920x1080@60 at (100,50)，Windows 实际放到 (-1920,50)，rect (-1920,50)→(0,1130)）。旧版只有 `changed:true, unchanged:false, ok:true` 和 3 行日志（请求→成功→实际），没有任何警告字段；新版为 `ok:true, applied:false, changed:true, unchanged:false, position_adjusted:true`，并多出第 4 行警告「注意：Windows 把虚拟屏位置调整为 (-1920,50)（请求的是 (100,50)）；位置与请求不同，沿用 Windows 的实际位置。」以及 requested 字段。因此旧证据已被取代；新版内部 `applied:false` 与 `changed:true/ok:true` 并存，不等于失败，而是「请求未应用但实际位置变了，故报告为使用系统位置」。引用时不要写「custom (100,50) 成功」。
2. **real2-poweroff-marker-fail.json 名不副实**：与 real2-poweroff-ok.json 字节完全相同（701 B、同 SHA-256），payload 是 ok:true、marker_removed:true、logs 只有正常两行；没有任何 marker 写入失败记录。它不能作为 marker-write-failure 证据，疑为复制 ok 文件/漏采。原始 75 文件里没有真正的「power-off 写标记失败」快照（只有 marker-remove-fail）。
3. **attach-owned 的四个失败文件内容完全一样**（353 B）：real2-attach-owned.json、-2000、-stored、-after-extend 均为 ok:false、ChangeDisplaySettingsEx rc=DISP_CHANGE_FAILED (-1)、logs=[]。之后没有同一直接 attach 调用的成功复测；成功的是 real2-attach-owned-fallback.json / -mode-fix.json（带 enable=true + prefer 的 attach）和 real2-extend-right.json（attach rc=-1 后扩展拓扑回退）。若最终报告写「attach 全部通过」会与证据矛盾；需明确最终验收口径是否接受回退路径，并说明四个失败快照是历史中间构建还是仍未修复。
4. **重复/零字节文件**：real2-status-now.json、real2-after-gates-status.json、real2-after-selfheal-status.json、real2-final-status.json 四者字节相同，且与 real-baseline-status.json 的 out 字符串字节相同（13,509 B）——只能说明多个时点都回到同一空闲基线，不能当成 4 次独立不同结果；real2-detach-owned 两条相同（106 B）；real2-poweroff-ok 与 marker-fail 相同；attach-owned 四条相同；4 个 0 B 文件为 real-detach.json 与 3 个 .err（real2-attach-missing-size.err、real2-attach-owned-mode-fix.err、real2-hz0-usage.err，空 stderr 本身正常）。
5. **第一轮证据的覆盖缺口（无 real2 复验）**：`stop`、`release`、`mirror`、`scan` 两种（baseline / after-enable）只有 real-*；retarget 的 1600x900@60 left、1600x900@120 above/below、reload 后 2000x1200 以及 missing-2000x1200→reload→after-reload 整条链只有第一轮记录。新轮只重测了 hz75、idempotent、snap-warn、nonoverlap 四个 retarget 形态。最终报告引用这些项时必须标「第一轮」。同理，旧轮没有归属 gate、XML、--hz 0、reload timeout、attach-owned 等证据。
6. **字段缺失/不可得**：原始 75 文件中没有 SHA256、没有 duration_ms、没有 live_monitors；没有全局 rc/exit code 记录（仅 real-baseline-status.json 包装有 rc:0/ms:105、real-topology-validate-after-enable.json 有 rc:0；vdd enable/fix-display 有 code:0；5 对 gate、hz0、badarg 等只有 ok:false，不记 rc）。耗时仅日志文本 1.6 秒（旧 reload）、1.3 秒（新 reload）和门禁 finished 值；baseline status ms=105。
7. **real2-retarget-hz75.json 的 requested.hz=90**，不是 75；只有日志「1920x1080 没有 75 Hz，改用 90 Hz」体现原始请求是 75。引用 requested 字段时不要误写成「请求 90」。
8. **real2-attach-missing-size.json 的 prefer 与 rect 不一致是预期回落**：prefer [2000,1200,60]，实际 rect 2160x1080@60，right=4720（不是 2000x1200、也不是 4480）。不要把该文件当作 2000x1200 attach 成功证据；它证明缺尺寸时回退到 2160x1080@60。
9. **real-vdd-enable.json 的 logs[0] 乱码**：「铏氭嫙灞忓凡閲嶆柊鍚啓鐢」含替换符，无法完整还原（可确认是编码错配形态）；最终文案一律引 real2-vdd-enable.json 的「虚拟屏已重新启用」。另外 real2-fix-display.err 是非 JSON 中文进度文本，且 .err 非空不代表失败。
10. **状态语义（避免误报）**：real2-final-status / after-gates / after-selfheal / status-now 的 `summary.ours=0, monitors=1, scan_count=29, state=node, enabled=false, adapter=null`，VDD node `problem=22, started=false, status=Error` 是清理完成/未启用时的正常空闲基线（与 real-baseline-* 一致），不是失败。`real2-before-reload-status.json` 的 `ours=1, monitors=1, state=ready` 中 adapter.attached=false（VDD 节点就绪但尚未挂到桌面），与后续 after-extend monitors=2 一致。poweroff-marker-remove-fail 的顶层 ok=false 与 release.ok=true 并存：释放成功、仅删标记失败。
11. **设备编号/adapter id 随轮次变化**：旧轮 DISPLAY31/32/33/34/35、path adapter 00000000:031A0203；新轮 DISPLAY37/38/39/40、adapter 00000000:04290EEC。不同文件中的编号不可相互代入；baseline 物理屏 DISPLAY1/adapter 00000000:0000DC8D 恒定。
12. **盘点过程中目录新增 2 个文件**：gates-rust-frozen-verifier.txt（3,721 B，00:28:51）、verifier-report.md（16,862 B，00:29:43，内容开头自述独立验证 PASS 等）。它们不属于最初的 75 文件快照，且可能仍在被并行 verifier 更新；本索引的逐项清单未覆盖它们。对外写「全部证据 75 个」时应注明快照时间，避免与目录当前 77 条目混淆。
13. **gates-rust-prebump.txt 的局限**：只捕获 cargo test（含 10 个 doc-test 0 tests），无独立 fmt/clippy/xtask 行；UTF-16LE 的 PowerShell stderr 记录 `NativeCommandError` 勿当失败；部分 Running 行被截断至 119 字符；文件名含 prebump，仅代表版本 bump 前的门禁。原 75 文件中没有任何 SHA-256；哈希只在后到的 verifier 文件出现（本次未复核）。

## 6. 一句话结论

原始 75 个文件 = 58 个可解析 JSON + 17 个非 JSON/空文件（1 个 0B .json + 9 .err + 6 .out + 1 .txt）；旧轮 1 个真实失败（real-detach.json 0B，已被 real2 修复）与 1 个静默 snap 旧版（已被 real2 警告版取代）；第二轮仍有 4 个同字节的直接 attach 失败快照（ok:false, rc=-1）并依赖回退路径成功；可明确判为预期失败的是 11 个场景/17 个文件；主要证据瑕疵是 real2-poweroff-marker-fail.json 与 ok 文件相同、real2-retarget-hz75.json 的 requested.hz=90、real2 未复验旧轮 stop/release/mirror 与部分 retarget。门禁 gates-rust-prebump.txt 为 UTF-16LE、963 passed / 0 failed。

