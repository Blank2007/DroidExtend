# 阶段 5 基准工具（stage5.py）

`tools/bench/stage5.py` 是 DroidExtend Rust 重写阶段 5 的基准 runner、统计对照与报告工具。纯 Python 标准库，不修改 `host/`、Rust 代码或任何旧行为；解析/统计复用 `tools/bench/stats.py`（未改动）。

英文版：[stage5-README.en.md](stage5-README.en.md)。

## 文件

| 文件 | 作用 |
| --- | --- |
| `stage5.py` | CLI：`env` / `run` / `compare` / `aa` / `report`（`--help` 有全部参数；文件顶部 docstring 有示例） |
| `stage5_runners.py` | 各 arm 的 runner、进程/资源采样接线、round.json 组装 |
| `stage5_trace.py` | dx-app JSONL trace、DroidCapture `--verbose` 行、adb logcat 的解析；窗口/分位/逐 AU 统计 |
| `stage5_metrics.py` | 把一轮的原始记录聚合成 `metrics`、`headline`，以及有效性判定 `evaluate_validity` |
| `stage5_monitor.py` | CPU%（进程 CPU 时间差分）、RSS（working set）、GPU（nvidia-smi）采样 |
| `stage5_compare.py` | A/B、A/A 对照：配对 bootstrap CI、Wilcoxon、Hodges-Lehmann、MDE、判定 |
| `stage5_report.py` | 目录级 markdown + JSON 汇总 |
| `stage5_util.py` | 公共小工具（JSON 原子写、sha256、rect/size 解析等） |
| `tests/test_bench_stage5.py` | 39 个合成单测（不依赖显示器/手机/dx-app） |

## 快速开始（PowerShell，仓库根）

```powershell
# 1) 环境记录：写 <out>/environment.json（文件 SHA256、git、GPU/驱动、显示布局、Python；admin_service 仅记录状态，不启动）
python tools/bench/stage5.py env --repo . --out tools/tmp/stage5-bench/env --no-admin

# 2) 单轮（示例：物理 DISPLAY1，rect 0,0,2560,1600，warmup 2s + 测量 8s）
python tools/bench/stage5.py run --arm old-native --out tools/tmp/stage5-bench/smoke --round-index 1 --tag smoke `
    --rect 0,0,2560,1600 --size 2560x1600 --fps 120 --duration 8 --warmup 2
python tools/bench/stage5.py run --arm native-direct --out tools/tmp/stage5-bench/smoke --round-index 1 --tag smoke `
    --rect 0,0,2560,1600 --size 2560x1600 --fps 120 --duration 8 --warmup 2
python tools/bench/stage5.py run --arm rust-native --out tools/tmp/stage5-bench/smoke --round-index 1 --tag smoke `
    --rect 0,0,2560,1600 --size 2560x1600 --fps 120 --duration 8 --warmup 2 `
    --dx-app rust/target/debug/dx-app.exe

# 2b) rust-session 真机轮（仅在 lead 放行手机后；不会自动唤醒/启动 app，除非加 --launch/--wake-after）
python tools/bench/stage5.py run --arm rust-session --out rust/target/tmp/stage5-bench --round-index 1 --tag device `
    --rect 0,0,2560,1600 --size 2560x1600 --fps 120 --duration 20 --warmup 5 `
    --dx-app rust/target/debug/dx-app.exe --force-stop --no-session-launch `
    --wake-after 1.5 --device-package com.droidextend `
    --device-component com.droidextend/com.droidextend.MainActivity
# --duration 是测量窗 20s；实际传给 dx-app 的会话时长 = warmup 5 + duration 20 + slack 1 + session-init 6 = 32 s

# 3) A/B 对照（自动配对同名轮次；A=候选新版，B=基线旧版）
python tools/bench/stage5.py compare --out tools/tmp/stage5-bench/smoke `
    --rounds tools/tmp/stage5-bench/smoke --a rust-native --b old-native --stem ab-native

# 4) A/A 噪声检查（同一 arm 的多轮，按 halves 或 alternating 拆两组比较）
python tools/bench/stage5.py aa --out tools/tmp/stage5-bench/aa-smoke --rounds tools/tmp/stage5-bench/aa-smoke --arm old-native --method halves

# 5) 目录级汇总：report.md + report.json
python tools/bench/stage5.py report --out tools/tmp/stage5-bench/smoke --aa
```

## 臂（--arm）

| arm | 实现 | 说明 |
| --- | --- | --- |
| `old-native` / `old-ddagrab` / `old-gdigrab` | 直接驱动旧 `host/capture.py` 的 `Capture`（内存内 importlib 加载，不启动 GUI、不改 host 代码）；子类 `RecordingCapture` 只接管 stderr 排空以保留全量日志 | backend=native / ddagrab / gdigrab |
| `native-direct` | 直接跑 `tools/native/DroidCapture.exe --verbose`（参数与 native 相同） | 逐帧 stderr 行给出 fresh/enc_ms/bytes/slot 等；比旧 Capture 多出逐 AU 指标 |
| `rust-native` / `rust-ddagrab` / `rust-gdigrab` | `dx-app media capture --backend native|ddagrab|gdigrab ... --trace FILE --json --root <repo>` | trace JSONL 解析；`--duration` 传 warmup+duration+slack |
| `rust-session` | `dx-app session run --capture <backend> --ensure-reverse --launch ... --trace FILE --json --root <repo>` + `adb logcat -v threadtime DroidExtend:V *:S` | 真机端到端；手机 perf 按 python 收包时间入窗 |
| `old-session` | 进程内加载旧 `host/session.py` 的 `Session` + `StreamServer`，临时把 `session_mod.Capture` 换成 `RecordingCapture` 子类（只记录 `get_units` 返回的 AU 与 stderr，不改代码）；cfg 设 `touch/match_phone/auto_launch/install_apk=False`，`s.adb=s.serial=None`，不调显示/VDD/force_stop 的 host 方法；ad reverse、force-stop、唤醒/启动 Activity 与 logcat 抓取由 runner 负责 | 真机端到端旧基线（需 `--force-stop --no-session-launch --wake-after 1.5`）；无逐 AU fresh/enc、无 send 事件（相关延迟段为 null） |

通用参数：`--width/--height/--size`、`--fps`、`--duration`（测量窗）、`--warmup`、`--rect X,Y,W,H`、`--encoder`（默认 h264_nvenc / hevc_nvenc）、`--codec h264|hevc`、`--quality`（CQ 20）、`--bitrate`（Mbps 20）、`--rate-control vbr|cbr`、`--preset p1`、`--gop`、`--draw-mouse`、`--adapter/--output`、`--dda-adapter/--dda-output-idx`、`--dx-app`、`--native-exe`、`--ffmpeg`、`--adb/--serial`、`--monitor-interval 0.5`、`--proc-names DroidCapture.exe,ffmpeg.exe,dx-app.exe`、`--gpu-index`、`--nvidia-smi`、`--no-monitor`、`--no-gpu-monitor`、`--startup-timeout`、`--no-logcat`、`--no-logcat-clear`、`--logcat-drain 1.5`、`--dx-extra`、`--slack 1.0`、`--session-capture native`、`--session-init 6.0`、`--no-session-launch`、`--force-stop`、`--wake-after SECONDS`、`--device-package com.droidextend`、`--device-component com.droidextend/com.droidextend.MainActivity`、`--note`、`--overwrite`。

注意：`dx-app media capture` 的默认 root 是 exe 所在目录（`rust/target/debug`），runner 会自动追加 `--root <repo>`；直接手工调用 dx-app 时也要带上。

## 每轮输出

`<out>/<arm>-rNN[-tag]/`：

- `round.json`：schema=`droidextend.bench.stage5.round/1`，含 settings、config_hash、commands(argv)、artifacts、environment 子集（dx-app sha256/size/mtime、GPU 名等）、clock_map、window、timing、metrics、headline、validity、warnings、summary（dx-app --json 原文）、errors、status。
- `trace.jsonl`（rust 臂为 dx-app 写的原始 trace；old/native-direct 臂为 bench 合成的等价 trace，事件带 `v:1`）。
- `stdout.txt` / `stderr.txt`；native-direct 另有 `native_frames.jsonl`、`stderr_timed.jsonl`；old 臂有 `old-log.jsonl`、`stderr_timed.jsonl`；rust-session 另有 `logcat.txt`、`logcat_timed.jsonl`、`stderr_timed.jsonl`。
- round 退出码：`run` 0=ok，2=invalid/failed（round.json 仍写出）。

## 测量窗与时钟

- 旧臂与 native-direct：Python `perf_counter_ns()//1000`，从首个 AU 到达起锚定；窗口 = 首 AU + warmup → + duration。旧臂的 AU 时间戳是 host `clock.now_us()`（`time.monotonic()`，Windows 毫秒粒度、同一 chunk 相同 stamp）——只用于 AU 顺序/间隔，不用作精确时间。资源采样窗用 Python 时钟。
- rust media 臂：锚点 = trace 第一个 `capture` 事件的 `t_stamp_us`（dx-app 单调时钟，相对进程内时钟初始化）；窗口 = anchor+warmup → +duration；资源采样窗 = `t_launch(python) + w0..w1`（误差 ≈ 进程创建+时钟初始化，ms~几十 ms）。
- rust-session：同上以 trace 首 capture 为锚；手机 perf/logcat 行按 Python 收到该行的时间入窗 `[t_launch+w0, t_launch+w1]`。
- `--duration`/`--warmup` 是测量窗；dx-app 实际总时长 = warmup+duration+slack（`--slack` 默认 1.0 s，确保窗口被帧覆盖）。
- **rust-session 另加 `--session-init`（默认 6.0 s）**：dx-app session 的 `elapsed_ms`/`--duration` 从进程启动起算，run4 实测 session_start 在 5.97 s、首帧 capture 在 5.9755 s，只传 `--duration 26` 最终只有 20.03 s 采集（用 5+20 窗会得到 1804 帧、90.2 fps 的假降速）。runner 传 `--duration = warmup+duration+slack+session-init` 并把 `session_init_allowance_s`、`warmup_plus_duration_plus_slack_s` 写进 `metrics.capture_meta`。
- rust-session 设备动作：先 `adb -s <serial> am force-stop <pkg>`（`--force-stop`）；dx-app 启动后 `--wake-after` 秒由后台线程依次 `input keyevent KEYCODE_WAKEUP` → `wm dismiss-keyguard` → `am start -n <component>`（默认不开；`--no-session-launch` 时不传 `--launch`，但仍带 `--ensure-reverse` 与 `--adb`；`--wake-after` 的后台线程独立于此开关）。每个动作的 argv/returncode/t_rel_ms 记在 `round.json.device_actions` 与 `commands`。
- rust-session 有 `t_recv_us` 的 logcat 事件分两套统计：全会话 `events`/`clock`（含启动瞬态）与测量窗内 `events_window`/`clock_window`。`evaluate_validity` 以窗内事件判 invalid；窗外有 invalid 事件只记 warning `startup_transient_events_outside_window:…`（另有 `events_outside_measurement_window:N`）。手机 perf 负值（-1 = N/A）按字段过滤并记 `phone.na_counts` + warning `phone_perf_na_fields:…`。
- old-session：`Session.start_stream(port=27183)` 启动旧 StreamServer；手机 hello 到达后旧 `_ensure_capture` 才启动 Capture（实测约 5.4–5.5 s，含 hello 等待与 Capture 的 1.2 s 就绪等待）。窗口锚点 = 首个 `get_units` 返回的 AU 的 host `t_stamp_us` + warmup；monitor/logcat 用 python 时钟，以该 AU 的 `t_poll_us` + warmup 锚定（host `clock.now_us` 与 `perf_counter_ns()//1000` 同基，实测差 −1 µs）。总时长由 runner 轮询到窗末再 `s.stop(restore_display=False, vdd_off=False)`（不依赖 dx-app / `--duration`）；`startup_ms` = 首个 Capture.start() 返回 − t_launch，`first_frame_ms` = 首 AU − t_launch，`stop_ms` = exit_us − stop_call_us；native perf 仍来自旧 Capture stderr 的 native perf 行。旧 host 模块被 import 后 bench 的 python 进程变为 DPI-aware，逻辑 monitor 从 2048x1280 变为 2560x1600，但物理模式/device 集不变 → 记 `display.dpi_virtualization_only=true` 与 warning，不算显示改动；真实 device 集或物理模式变化仍 invalid。

### 延迟估计（native-direct / rust-native）

- `t_stamp` = Python（native-direct）读到包含该 AU 的 stdout chunk 的时刻；`native_t_out_us` 来自 `--verbose` 行（native-direct）或 trace 的 `native_t_out_us`（rust-native）。**rust-native 的 trace 自带 `native_t_enc_done_est_us` / `native_t_enc_start_est_us`（与 `t_stamp_us` 同一相对域）时直接采用**；`native_t_out_us` 是绝对 QPC，与相对 `t_stamp_us` 不同域，aligner_offsets 只接受 |t_stamp−t_out| ≤ 60 s 的 pair（否则忽略、不参与 offset）。native-direct 两者同在 Python 时钟域，仍用 offset=min(t_stamp−t_out)。
- `offset = min(t_stamp - native_t_out)`（native-direct 全 trace 的最小收包延迟）；`t_enc_done_est = min(native_t_out + offset, t_stamp)`；`t_enc_start_est = t_enc_done_est - round(enc_ms*1000)`。若 trace 事件自带 `native_t_enc_done_est_us/native_t_enc_start_est_us` 则直接用。
- `stamp_minus_enc_done` = t_stamp − t_enc_done_est；`enc_start_to_stamp` = t_stamp − t_enc_start_est；`enc_duration_est` = enc_ms；`send` 相关（`stamp_to_send_ms`、`send_call_ms`）仅当 trace 有 `send` 事件。
- 这是**保守的下界估计**：offset 取最优一次，等价于把最好一条的 stdout 收包延迟归零；不含 socket send。raw `t_stamp−native_t_out` 的 min/p50/max 在 `metrics.capture_meta.raw_stamp_minus_t_out_us`。
- rust-session 额外给出：`send_to_release_est` = 手机 latency p50/p90（窗口内各 native perf 窗口的中位数）− `stamp_to_send` p50/p90；`enc_start_to_release_lower_est` = 手机 latency + `enc_start_to_stamp`。

## 指标（metrics / headline）

| 键 | 含义 |
| --- | --- |
| `capture_*` | 窗口内 AU 数、整窗 FPS、1 s 分箱 FPS（`fps_windows`，mean/min/max）、Mbps、关键帧数/比例、`au_gap_*`（相邻 AU 到达间隔 p50/p90/p99/max/mean）、`au_bytes_*`、`same_stamp_fraction`、`gap_span_fps` |
| `fresh_ratio`、`fresh_frames`、`fresh_total_pairs`、`repeat_frames`、`repeats_runs`、`repeats_max` | 逐 AU `fresh` 标志（仅 native-direct / rust-native）；旧 Capture 与 ffmpeg 臂为 null |
| `enc_ms_p50/p90/p99/max/mean/count` | 逐 AU `enc_ms`（仅 native-direct / rust-native） |
| `native_perf_*`、`acq_gap_p50_ms`、`dropped(/max)`、`repeats_*` | DroidCapture 的 native perf 窗口（窗口内逐秒采样，`native_perf_windows`；中位数/最大值聚合）；native-direct 的 acq_gap 来自 perf 窗口，或从 AU gap 也可交叉看 `au_gap_p50_ms` |
| `startup_ms`、`first_frame_ms`、`stop_ms`、`wall_ms`、`duration_ms`、`exit_code` | 启动到首 AU、停止耗时（旧臂 kill 到回收）、总墙钟、dx-app summary duration、退出码 |
| 延迟段 `*_p50/p90/p99/max/mean_ms` | `stamp_minus_enc_done`、`enc_start_to_stamp`、`enc_duration_est`、`stamp_to_send`、`send_call`、`send_to_release_est`、`enc_start_to_release_lower` |
| `phone_*`、`recv_fps_mean/median`、`shown_fps_mean/median`、`latency_p50_ms`、`latency_p90_ms`、`latency_max_ms`、`net_ms_median`、`iq_ms_median`、`codec_ms_median`、`dec_ms_median`、`dropped_out`、`skipped` | 手机 perf 行（仅 rust-session；窗口内窗口级采样，窗口级值的中位数/最大值） |
| `clock_resync_count`、`clock_fix_count` | logcat 事件计数（仅 rust-session） |
| `gpu_*` | nvidia-smi 采样：util mean/p90/max、显存 used mean/max、显存 util、power mean/max、temp mean/max、图形时钟；无 nvidia-smi → `gpu: null` + warning |
| `cpu_*`、`rss_*` | 进程 CPU%（单核=100，可 >100；`cpu_total_mean_pct` 为全部目标进程之和，分进程 `cpu_<key>_mean_pct`）、RSS working set MB；`cpu_host_*` 为 bench runner 自身 |

`metrics` 还保留原始结构（`capture`、`fresh`、`enc`、`native`、`latency`、`sends`、`phone`、`resources`、`events`、`clock`、`capture_meta`），`headline` 是扁平数值表供对照/报告用。

`validity`：硬性原因（`no_measured_frames`、`invalid_events:*`、session 无 phone perf、`trace_bad_lines`、run 失败）→ `valid=false`、status=invalid；警告（soft/warning events、no_gpu_samples、资源窗口回退、FPS 低于目标 90% 的分箱数、fps 高于 110% 的分箱数、native perf 窗口回退/缺失、capture_meta.notes）。

## compare / aa：统计口径

- 配对：`compare --a <armA> --b <armB>`（缺省自动选两臂）按 `round_index` 配对（`--paired-by auto|index|order|none`）；缺轮次/数量不等时告警并按可用对。`aa` 把同一 arm 的多轮按 `halves`（前 k vs 后 k）或 `alternating`（奇偶）拆两组，按顺序配对。
- 每指标输出：两组 mean/SD/CV、差值 A−B（median 或 mean，`--stat`）、配对差值 SD、`mde_2sd = 2*SD_diff`、`mde_floor`（预注册门限）、`mde = max(2*SD_diff, floor)`；配对百分位 bootstrap 95% CI（`--n-boot` 默认 10000，seed 0）；Wilcoxon signed-rank（n≤12 精确，否则正态近似）；Hodges-Lehmann 配对偏移；`within_noise = not (CI 排除 0 且 |diff| 超过 MDE)`；判定 `regression/improvement/ci_excludes_zero_below_mde/inconclusive/insufficient_data`；另给 `noise_verdict = within_noise|beyond_noise|insufficient_data|insufficient_replicates`。
- 门限（`stage5_metrics.MDE_FLOORS`，ms 除非注明）：latency p50 1.0、p90 2.0、max 3.0；net/iq/dec 1.0；codec 2.0；stamp_to_send p50 0.5；enc p50 1.0、p90 2.0、p99 3.0、native_perf_enc_p50_ms_median 1.0；acq_gap 1.0；au_gap p50 1.0/p90 2.0/p99 3.0/max 3.0；capture/phone/recv/shown FPS 0.5–1.0；fresh_ratio 0.02；GPU util 5%、显存 50MB、功耗 5W、温度 2°C；CPU 5 个百分点；RSS 50MB；startup/first_frame/stop/wall 200ms；clock_resync / clock_fix 0（任何变化都算超噪声）；计数类 1。未列出的键按后缀推断（`_p50_ms`/`_median`→1，`_p90_ms`→2，`_p99_ms`/`_max_ms`→3，`_pct`→5，`_mb`→50，`_fps`→1，`_mbps`→2，否则 0）。
- 小样本：n=1 时 SD 不可估 → `mde=null`、`noise_verdict=insufficient_replicates`、`within_noise=null`（此时 CI 为退化区间，不应据此判定显著性）。一般建议每臂 ≥ 5–8 个交替轮次。
- `compare`/`aa` 写 `<out>/<stem>.json` 与 `.md`；`report` 写 `<out>/report.json` 与 `report.md`（每臂聚合、默认配对 A/B 表、可选 A/A）。

## 冒烟快照（2026-12-18，物理 DISPLAY1，非提权；rect 0,0,2560,1600，2560x1600@120，warmup 2 + 8 s）

目录 `tools/tmp/stage5-bench/smoke/`（`report.md`/`report.json`）；`tools/tmp/stage5-bench/aa-smoke/` 是 4 轮 old-native 的更早 A/A 运行（之后 round.json 才加 `display` 字段）。dx-app 固定为 `rust/target/debug/dx-app.exe`（sha256 `b969a4ffc97b35e773469cec9ae7b45b8557f13de0a5aa74ce0934cbdedb62979`，mtime 2026-12-18 03:06:51 +08；旧 hash `55d5beac…94854` 的冒烟已被覆盖）。

| arm | 窗内帧 | FPS | fresh_ratio | enc ms p50/p90/p99 (max) | au_gap p50/p90 ms | startup ms | CPU% | RSS MB | GPU util%/W/°C |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| old-native | 960 | 120.0 | —（旧 Capture 不暴露） | —（native perf 窗口：enc_p50 median 2.29 / enc_p90 median 2.79） | 8.339 / 9.297 | 1270 | 3.08 | 58.86 | 15.25 / 21.71 / 52 |
| native-direct | 960 | 120.0 | 0.9865（repeats_max 3） | 2.27 / 2.86 / 3.81 (4.05) | 8.324 / 9.299 | 234.5 | 5.40 | 58.72 | 15.44 / 22.02 / 53 |
| rust-native | 960 | 120.0 | 0.9719（repeats_max 1） | 2.18 / 2.71 / 3.05 (3.62) | 8.334 / 9.165 | 1267 | 20.01 | 115.0 | 18.06 / 24.74 / 52 |
| rust-ddagrab（显式 `--dda-adapter 0 --dda-output-idx 0`） | 960 | 120.0 | —（ffmpeg 臂无 fresh） | —（无逐 AU enc_ms，无 native perf） | 3.496 / 19.82（双峰突发） | 1203 | 7.56 | 133.2 | 14.5 / 21.49 / 53 |
| rust-gdigrab | 995 | 124.4（1 个 1s 窗超 110% → warning） | — | — | 7.209 / 11.41 | 1204 | 465.5 | 319.1 | 16.69 / 20.74 / 53 |

以上只是单轮冒烟（验证脚本/指标通路），不是性能结论：各 1 轮 → compare 全部 insufficient_replicates。所有轮 `display.changed=false`。

**显示状态更正**：`display_layout()` 里的 2048x1280 是**非 DPI-aware 的 Python 进程看到的虚拟化坐标**（GetSystemMetrics 在 125% 缩放的屏上返回 2048x1280），`EnumDisplaySettings` 的物理模式始终是 2560x1600 @ 300Hz、1 个 monitor、bounds 0,0,2560,1600 —— 02:58 前后主屏并未被改动。现在每轮 round.json 记录 `display.before/after`（`changed` 时该轮判 invalid）与 `width/height`（虚拟化）＋ `physical_width/physical_height`。

**rust-session 离线 replay（run4，`tools/tmp/stage5-bench/replay_run4.json`）**：非实跑 bench（lead 的 run4 素材用 `replay_run4.py` 回放，logcat 行时间用设备时间戳相对映射到 trace 单调时钟，需注明）。warmup 2 + 8 s → 960 帧 120.0 fps，fresh 0.9833，enc p50/p90/p99/max 2.21/2.81/3.48/4.01，native_perf enc_p50 median 2.26，dropped 0，stamp_to_send p50 0.087，stamp_minus_enc_done p50 5.024，enc_start_to_stamp p50 7.368，phone latency p50/p90/max 12/14/48 ms，net 0 / iq 2 / codec 10 / dec 14 ms，recv 120 / shown 120 fps，send_to_release_est p50 11.913，enc_start_to_release_lower p50 19.368；validity ok（窗内无 invalid 事件；窗外启动瞬态有 behind、clock_fix_early 各 1 → 仅 warning）。run4 的 4 行手机 perf 只落在窗口内 2 行（logcat perf 行间隔不均匀：2.0/6.0/6.0 s），所以 `phone_perf_windows=2`（不触发 `only_one_phone_perf_window` 警告）。

**run4 教训**：dx-app session 的 `elapsed_ms` 从进程启动起算，session_start 在 5.97 s → `--duration 26` 实际只采 20.03 s；故加了 `--session-init`（默认 6.0 s）。另外该 trace 的 `native_t_out_us` 是绝对 QPC 而 `t_stamp_us`/`native_t_enc_done_est_us` 是相对域，aligner 只接受 ≤60 s 的 pair，rust-native 直接采用 trace 自带的 enc_done/enc_start 估计。

## 已知限制 / 风险

1. **旧 Capture 无逐帧 fresh / enc_ms**：`old-*` 只有 native perf 窗口值与 python 收包时间 → fresh_ratio 为 null；旧臂的 AU 时间戳是 host `monotonic()` 毫秒粒度。native-direct 才能拿到逐 AU fresh/enc_ms。
2. **ffmpeg 臂（rust-ddagrab / rust-gdigrab）**：dx-app 当前 trace 的 `enc_ms`/`fresh`/`native_*` 全为 null，summary `fresh.unknown=N`、`fresh_ratio=null`、`enc_ms.count=0` → 无法给 fresh/enc 分位；bench 会在 notes/validity.warnings 注明。ddagrab 窗口内到达间隔双峰（约 3.5ms 与 19.5ms），gdigrab 前几秒实际帧率高于 120（`fps_above_110pct_target_in_N_windows` 警告）。这些是管线行为，bench 只测量、不修正。
3. **native-direct 延迟是下界估计**（见上）；`t_stamp` 含 Python 读取/调度的抖动；`--verbose` 行与 stdout AU 按 FIFO 配对，若数量不等会写 note 并只配到较短长度。
4. **会话臂真机覆盖**：`rust-session` 与 `old-session` 已各跑过真机轮（见交付说明/round.json），但手机 perf 行按 python 收包时间入窗（与手机时钟有收包延迟级偏差）；logcat perf 行稀疏（约每 6 s 一行，窗口内可能只有 2–4 行）→ `phone.windows<2` 只警告。`--no-logcat` 时 phone=null → invalid。手机用 -1 表 N/A 的字段被过滤并记 `phone.na_counts`。logcat 里没有 DXU1 shown_fps 时回退 summary 的 client 统计（rust-session: `summary.client.last_stats`；old-session: `server.client_stats`，均为单次快照，非窗口均值，已在 notes/dxu1_source 说明）。old-session 没有 trace send 事件 → `stamp_to_send_*`/`send_call_*`/`send_to_release_est_*`/`enc_start_to_release_lower_*` 为 null，也没有逐 AU `fresh`/`enc_ms`。
5. **显示状态**：非 DPI-aware 进程在 125% 缩放下 `GetSystemMetrics` 返回 2048x1280（虚拟化），**不是显示被改**；物理模式看 `display.physical_width/height`（2560x1600@300Hz）。每轮记 `display.before/after`；真实 device 集或物理模式变化 → `changed=true` 且该轮 invalid；仅逻辑坐标因 DPI 感知变化 → `display.dpi_virtualization_only=true` + warning，不 invalid（old-session 首个 pilot 曾因此误判 invalid，已修）。并发改显示/切 VDD/手机投屏时不要跑本地采集；ddagrab 建议显式 `--dda-adapter 0 --dda-output-idx 0`。
6. **采样**：GPU 为 nvidia-smi 轮询（~0.5 s，冷启动可能数秒 → 连续失败才禁用）；CPU% 为进程 CPU 时间差分（单核=100）并包含子进程；RSS 为 working set。无 nvidia-smi → gpu=null + warning。
7. 资源采样窗按 python 时钟对齐（rust 臂用 `t_launch + trace t`，误差为进程启动+时钟初始化）；超过窗口的样本舍弃，若窗内无样本则回退全量并警告。
8. **MDE 依赖 SD**：轮次少时 SD 不稳、MDE 可能虚小；`within_noise` 不是等效性检验；A/A 应作为每次对照的前置门禁。
9. `--overwrite` 只删除 `<out>/<arm>-rNN[-tag]` 直接子目录（已校验父目录）；不会碰 out 下其他文件。

## 测试

```powershell
python -m unittest tests.test_bench_stage5 tests.test_bench_stats
```

当前 39 个 stage5 合成单测 + 68 个既有 stats 单测 = 107 tests OK（~1.35 s）。合成单测不依赖显示器、dx-app、adb 或 nvidia-smi；`env --no-admin` 只读本机环境。

## 相关文档

- `tools/tmp/stage5-contract.md`（阶段 5 契约 §4/§5）
- `docs/Rust迁移深度审计报告.md` §10.3–10.7（统计口径）
- `docs/阶段0-性能基线与测试计划.md`、`docs/阶段0验收报告.md`
- `docs/阶段4-显示控制.md`
