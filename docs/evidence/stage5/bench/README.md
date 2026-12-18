# 阶段 5 基准证据（bench）

本目录是阶段 5 性能验收所用的最终一轮基准运行的归档（采集/发送/手机呈现/资源占用/A-A 噪声/对照）。原始 59.28 MB 轮次目录（含 trace、logcat）不在仓库中；这里保留每轮 `round.json`、汇总报告、成对对比 JSON/Markdown 与环境快照，足以复算所有 headline 指标与统计量。

## 1. 运行环境与身份

- 时间：2026-12-18 21:20–22:11（+08:00），所有 58 个正式轮串行执行（同一时间只跑一轮，同一部手机）。
- 主机：Windows 11 10.0.26100；NVIDIA GeForce RTX 5070 Laptop GPU（驱动 591.86）+ AMD Radeon(TM) 610M；主屏 2560x1600@300；测试模式为扩展屏 2560x1600@120（虚拟屏，MttVDD 驱动）。
- 手机：小米平板 24091RPADC（`d1de99c4`，物理 2136x3200 面板 120Hz），安装 2.4.9（versionCode 65），adb reverse tcp:27183/27184。
- 采集/编码 sidecar：`tools/native/DroidCapture.exe` 221,696 B，SHA256 `4febc77854bd6406e453a1ae11e3c15b55119a834a7e3f4d3beca97ad4ba95db`；`tools/ffmpeg/bin/ffmpeg.exe` 81,114,624 B，SHA256 `e9fd5e71…`（完整值见 `env/environment.json`）。
- 被测 `dx-app.exe`（debug）：4,587,008 B，SHA256 `64b6af9724e5ae4d7d9392b4a0ed6b0438da83dd40bf7717c03b499e0ce4133f`，构建时间 2026-12-18 21:34:03（含 H-07 关键帧修复与 MAJOR-1 失败语义修复）。`env/environment.json` 采集于 21:20，当时记录的 dx-app 哈希是更早的 16:02 构建 `e2e7df…`；每个 `round.json` 的 `environment.files.dx_app.sha256` 才是该轮实际哈希（rust 臂全部为 `64b6af…`）。
- `native-direct`/`old-ddagrab`/`old-gdigrab`/`old-native` 不经过 dx-app，因此这些轮次没有 dx-app 哈希。
- 之后 22:26 的 H-08 修复（`rust/dx-app/src/cli/session.rs`：CLI 轮询把 2 s snapshot 超时当致命错误，导致 `--capture auto` 启动回退链超过 2 s 时会话被自行中止）只改 CLI 等待逻辑，不触碰采集、编码、发送、trace 格式；因此本目录的 bench 结论适用于最终代码，但最终发布构建的 exe 哈希不同（报告会列出）。

## 2. 分组与轮次（58 个有效正式轮）

| 组 | 目录 | 对照臂 | 轮数 | warmup / 测量窗 | 说明 |
| --- | --- | --- | --- | --- | --- |
| P2 端到端 | `reports/p2-report.md` | old-session (Python 2.4.9) vs rust-session (`dx-app session run --capture native`) | 5+5 | 5 s / 20 s | 主验收：两者都连真机 2.4.9、`am start` 后自动连接 |
| A/A 噪声 | `reports/aa-report.md` | rust-session 6 轮、old-session 6 轮 | 6+6 | 5 s / 20 s | halves（r1-3 vs r4-6）与 alternating（r1,3,5 vs r2,4,6）两种切分 |
| P3 native 去编排 | `reports/p3-nd-report.md` | native-direct（裸 DroidCapture --verbose）vs rust-native（`dx-app media capture --backend native`） | 5+5 | 3 s / 15 s | 排除会话/手机，验证 Rust 编排开销 |
| P3 ddagrab | `reports/p3-dd-report.md` | old-ddagrab vs rust-ddagrab | 5+5 | 3 s / 15 s | 固定 `--dda-adapter 0 --dda-output-idx 0` |
| P3 gdigrab | `reports/p3-gd-report.md` | old-gdigrab vs rust-gdigrab | 3+3 | 3 s / 15 s | 软件采集回退臂，CPU 很高 |
| P3 old-native | `reports/p3-on-report.md` | old-native（旧 Python Capture native）vs rust-native | 5+5 | 3 s / 15 s | 旧 Python 直接驱动同一 DroidCapture |

- 另有一轮 `old-session-r03-aa` 因测量窗内出现一次 `clock_fix`（invalid_events）被判 invalid，已移到 `invalid/` 并重跑该轮（重跑后 valid）；`smoke` 轮不计入。
- `rounds/` 存 58 个有效轮的 `round.json`，`invalid/` 存被替换的 1 轮；`rounds-index.json` 是每轮的组/臂/轮号/状态/原因/dx-app 哈希/部分 headline 摘录。
- 成对对比在 `compare/`：`ab-p2-rust-session-vs-old-session`、`ab-p3-rust-native-vs-native-direct`、`ab-p3-rust-native-vs-old-native`、`ab-p3-rust-ddagrab-vs-old-ddagrab`、`ab-p3-rust-gdigrab-vs-old-gdigrab`、`aa-{rust,old}-session-{halves,alternating}`（`.md` + `.json`）。

## 3. 口径与统计

- 采集：`DroidCapture --verbose` 逐帧 `fresh`、`enc_ms`、`t_out`；Rust 臂在 AU 边界打 `t_stamp_us`，并按 `t_stamp − enc_ms` 得 `t_enc_start_est` 上界（DroidCapture 的 `t_out` 与 Rust 单调钟原点不同，不能直接相减）。
- 发送：`send` trace 事件在帧写完成后打 `t_send_us`；`wire_bytes = 12 B 帧头 + payload`。
- 手机端：从 logcat 的 `perf` 行取 `latency_p50/p90/max`（旧口径：host 帧时间戳 → `releaseOutputBuffer`，不是 SurfaceFlinger 真上屏），`net/iq/codec/dec` 同理；`skipped/dropped_out/clock_*` 按窗口统计。
- 采集 FPS、fresh 占比、逐 AU 编码耗时、AU 间隔均按测量窗内（去掉 warmup 与尾部）计算。
- 对比：按 `round_index` 配对（A=新，B=旧），`diff = median(A−B)`；配对 bootstrap 95% CI（10,000 次，seed 0）；`MDE = max(2×SD_diff, floor)`；Wilcoxon 符号秩检验（n=5 时最小双侧 p=0.0625，故 p 值只能作辅助）。指标分类：`within_noise`（|diff|≤MDE 或 CI 含 0）、`beyond`（超噪声，改善/退化）、`insufficient`（某一臂缺该指标）。
- 资源：`cpu_combined_mean` / `rss_all_mean` = 目标进程（DroidCapture.exe、ffmpeg.exe、dx-app.exe）+ bench Python 进程（old-session 的旧 host 运行在 bench Python 进程内，必须计入才可比；`stage5_runners.py` 的 `make_monitor` 使用 `host_pid=os.getpid()`）。GPU 来自 `nvidia-smi`。

## 4. 结果摘要

- **P2 端到端（old-session → rust-session，各 5 轮，全部 ok/valid）**：采集 FPS 120.00→120.00；手机 `latency_p50` 14.0±1.0→14.4±0.894 ms（diff +1.0，MDE 3.033，CI[-2,2]，噪声内）；`latency_p90` 18.2→18.8 ms（噪声内）；`recv_fps` 120→120，`shown_fps` 120→119.8；`dropped` 0→0；`fresh_ratio` 仅 Rust 可测 0.9858–0.9933；native perf `enc_p50` 2.362→2.370 ms、`enc_p90` 2.786→2.814、`acq_gap_p50` 8.358→8.344；GPU 15.29→15.37%、21.84→21.97 W；CPU combined 12.10→16.54%（diff +3.03 < MDE 5.0，噪声内）；RSS 95.14→96.39 MB（< MDE 50）；`startup_ms` 5384.7→4769.3（改善经 MDE/CI）与 `first_frame_ms` 5389.0→4769.3（改善）。
- **A/A 噪声**：rust-session halves 44/44、alternating 44/44 在噪声内；old-session halves 32/32、alternating 32/32 在噪声内（old 无逐 AU fresh/enc/stamp 指标，故 32 项）。
- **P3 native-direct → rust-native**：仅 `startup_ms`/`first_frame_ms` 退化（1259.1 vs 272.1 ms；Rust 默认 1200 ms 启动稳定窗；旧 Python 亦 wait 1.2 s 后才起 reader），其余（FPS、fresh、enc p50/p90/p99/max、native perf、GPU、CPU、RSS）噪声内。
- **P3 rust-native vs old-native**：无退化；`startup` 1253 vs 1277 ms 噪声内；`fresh_ratio` 仅 Rust 可测；`enc_p50` 2.366 vs 2.322 ms、`acq_gap` 8.350 vs 8.352。
- **P3 rust-ddagrab vs old-ddagrab**：`startup` 1203 vs 2628 ms 改善；FPS/AU 间隔/GPU/RSS 噪声内；两者都无逐 AU fresh/enc（ffmpeg showinfo 不提供）。
- **P3 rust-gdigrab vs old-gdigrab**（n=3）：`capture_fps_window_min` 改善；FPS 121.04 vs 119.84（<MDE）；CPU 约 368% vs 359%（gdigrab 本身高 CPU）；RSS 339 vs 330 MB；无退化。
- 完整表与逐指标 CI/MDE/p 值见各 `reports/*-report.md` 与 `compare/*.md`。

## 5. 限制

- 手机 `perf` 行有节流（约每 2 s 一条且数值不变时可能更稀），`latency`/`net` 指标按窗口内行取中位，样本少；A/A 中 rust-session 的 latency_p50/net/startup 等有少量超噪声项，故「噪声内」不等于统计等效。
- 逐 AU `fresh`、`enc_ms`、`t_stamp → t_send` 只有 Rust 臂提供；old-session 旧口径在 host 读包时共戳，无法给出逐 AU 对照；native perf 来自 DroidCapture 每 5 s 一行，P3 的 15 s 窗约 2–3 行，`enc_p50` 对比按行中位。
- P3 gdigrab n=3；P3 各臂的 `startup` 定义受 bench 固定等待与后端自身启动时间影响。
- 真上屏（SurfaceFlinger/FrameTimeline）未测量；手机端 latency 是 `releaseOutputBuffer` 时刻口径。

## 6. 复算

原始轮次目录（含 trace/logcat）在作者机器 `tools/tmp/stage5-bench-final/`（未入库）。用仓库的 `tools/bench/stage5.py` 可对单轮重算 `round.json`，例如：

```powershell
python tools/bench/stage5.py run --arm rust-session --round-index 1 --tag paired20 --out tools/tmp/stage5-bench-final/p2 --dx-app rust/target/debug/dx-app.exe --rect 0,0,2560,1600 --size 2560x1600 --fps 120 --duration 20 --warmup 5 --force-stop --no-session-launch --wake-after 1.5
```

报告与对比由 `tools/tmp/stage5-bench-final/_build_reports.ps1` 生成：对每个组目录执行 `stage5.py report --out <dir> --aa`，再对每个对照组执行 `stage5.py compare`。

---

# Stage 5 Benchmark Evidence (English)

This directory archives the final benchmark round used for Stage 5 acceptance (capture / send / phone presentation / resource use / A-A noise / baselines). The raw 59.28 MB round tree (with traces and logcat) is not committed; per-round `round.json`, summary reports, paired-comparison JSON/Markdown and the environment snapshot are kept so every headline and statistic can be recomputed.

## 1. Environment and identity

- Run 2026-12-18 21:20–22:11 (+08:00); all 58 formal rounds ran serially on one phone. Host: Windows 11 10.0.26100, NVIDIA GeForce RTX 5070 Laptop GPU (driver 591.86) + AMD Radeon 610M, 2560x1600@300 main display; test target is a 2560x1600@120 extended virtual display (MttVDD). Phone: Xiaomi Pad 24091RPADC (`d1de99c4`, 2136x3200, 120 Hz panel), app 2.4.9 (versionCode 65), adb reverse tcp:27183/27184.
- Sidecars: `tools/native/DroidCapture.exe` 221,696 B SHA256 `4febc77854bd6406e453a1ae11e3c15b55119a834a7e3f4d3beca97ad4ba95db`; `tools/ffmpeg/bin/ffmpeg.exe` 81,114,624 B (`env/environment.json`).
- Tested `dx-app.exe` (debug): 4,587,008 B SHA256 `64b6af9724e5ae4d7d9392b4a0ed6b0438da83dd40bf7717c03b499e0ce4133f` (built 21:34:03, includes the H-07 keyframe fix and the MAJOR-1 failure-semantics fix). `env/environment.json` was captured at 21:20 and records the earlier 16:02 build `e2e7df…`; the authoritative hash per round is `environment.files.dx_app.sha256` in each `round.json` (all Rust-arm rounds show `64b6af…`).
- `native-direct`, `old-ddagrab`, `old-gdigrab` and `old-native` do not use dx-app and carry no dx-app hash.
- The H-08 fix at 22:26 (`rust/dx-app/src/cli/session.rs`: the CLI poll treated a 2 s snapshot timeout as fatal, aborting `--capture auto` when the backend fallback chain took longer than 2 s) touches only CLI waiting, not capture, encoding, sending or trace format. The bench conclusions therefore apply to the final code, while the final release build has different hashes (listed in the report).

## 2. Groups and rounds (58 valid formal rounds)

| Group | Report | Arms | Rounds | Warmup / window | Note |
| --- | --- | --- | --- | --- | --- |
| P2 end-to-end | `reports/p2-report.md` | old-session (Python 2.4.9) vs rust-session (`dx-app session run --capture native`) | 5+5 | 5 s / 20 s | main acceptance; both connect the real phone app 2.4.9 |
| A/A noise | `reports/aa-report.md` | rust-session 6, old-session 6 | 6+6 | 5 s / 20 s | halves (r1-3 vs r4-6) and alternating (r1,3,5 vs r2,4,6) |
| P3 native-direct | `reports/p3-nd-report.md` | native-direct (bare DroidCapture --verbose) vs rust-native | 5+5 | 3 s / 15 s | isolates Rust orchestration overhead |
| P3 ddagrab | `reports/p3-dd-report.md` | old-ddagrab vs rust-ddagrab | 5+5 | 3 s / 15 s | pinned `--dda-adapter 0 --dda-output-idx 0` |
| P3 gdigrab | `reports/p3-gd-report.md` | old-gdigrab vs rust-gdigrab | 3+3 | 3 s / 15 s | software fallback, high CPU |
| P3 old-native | `reports/p3-on-report.md` | old-native vs rust-native | 5+5 | 3 s / 15 s | old Python Capture driving the same DroidCapture |

- One `old-session-r03-aa` round was invalid (a `clock_fix` event inside the measurement window), moved to `invalid/` and rerun valid; the `smoke` round is excluded.
- `rounds/` holds the 58 valid `round.json`; `invalid/` holds the replaced round; `rounds-index.json` lists group/arm/round/status/reasons/dx-app hash/selected headline per round.
- Paired comparisons live in `compare/` (`.md` + `.json`).

## 3. Definitions and statistics

- Capture: `DroidCapture --verbose` per-frame `fresh`, `enc_ms`, `t_out`; Rust arms stamp `t_stamp_us` at AU boundaries and derive `t_enc_start_est = t_stamp − enc_ms` as an upper bound (DroidCapture `t_out` uses a different clock origin).
- Send: the `send` trace event stamps `t_send_us` after the whole frame is written; `wire_bytes = 12 B frame header + payload`.
- Phone: `perf` logcat lines give `latency_p50/p90/max` (legacy definition: host frame stamp → `releaseOutputBuffer`, not true SurfaceFlinger presentation), plus `net/iq/codec/dec`; `skipped/dropped_out/clock_*` are windowed.
- FPS, fresh ratio, per-AU encode time and AU gaps use the measurement window only.
- Comparison: paired by `round_index` (A=new, B=old); `diff = median(A−B)`; paired bootstrap 95% CI (10,000 draws, seed 0); `MDE = max(2×SD_diff, floor)`; Wilcoxon signed-rank (with n=5 the smallest two-sided p is 0.0625, so p is auxiliary). Classes: `within_noise`, `beyond`, `insufficient`.
- Resources: `cpu_combined_mean` / `rss_all_mean` sum target processes (DroidCapture.exe, ffmpeg.exe, dx-app.exe) and the bench Python process (`host_pid=os.getpid()`), because old-session runs the old host in-process; GPU from `nvidia-smi`.

## 4. Result summary

- **P2 (old-session → rust-session, n=5 each, all ok/valid)**: capture FPS 120.00→120.00; phone `latency_p50` 14.0±1.0→14.4±0.894 ms (diff +1.0, MDE 3.033, CI[-2,2], within noise); `latency_p90` 18.2→18.8 ms (within noise); `recv_fps` 120→120, `shown_fps` 120→119.8; `dropped` 0→0; `fresh_ratio` only measurable for Rust 0.9858–0.9933; native perf `enc_p50` 2.362→2.370 ms, `enc_p90` 2.786→2.814, `acq_gap_p50` 8.358→8.344; GPU 15.29→15.37%, 21.84→21.97 W; combined CPU 12.10→16.54% (diff +3.03 < MDE 5.0); RSS 95.14→96.39 MB (< MDE 50); `startup_ms` 5384.7→4769.3 and `first_frame_ms` 5389.0→4769.3 (improved beyond MDE/CI).
- **A/A**: rust-session halves 44/44 and alternating 44/44 within noise; old-session halves 32/32 and alternating 32/32 within noise (old lacks per-AU fresh/enc/stamp metrics).
- **P3 native-direct → rust-native**: only `startup_ms`/`first_frame_ms` regress (1259.1 vs 272.1 ms; Rust keeps the 1200 ms startup-stability window, matching the old Python `sleep(1.2)` before reading); all other metrics are within noise.
- **P3 rust-native vs old-native**: no regression; startup 1253 vs 1277 ms within noise; `enc_p50` 2.366 vs 2.322 ms, `acq_gap` 8.350 vs 8.352; GPU/CPU/RSS within noise or below MDE.
- **P3 rust-ddagrab vs old-ddagrab**: startup 1203 vs 2628 ms improved; FPS/AU gaps/GPU/RSS within noise; neither arm has per-AU fresh/enc.
- **P3 rust-gdigrab vs old-gdigrab** (n=3): `capture_fps_window_min` improved; FPS 121.04 vs 119.84 (<MDE); CPU ~368% vs 359%; RSS 339 vs 330 MB; no regression.
- Full tables with CI/MDE/p are in `reports/*-report.md` and `compare/*.md`.

## 5. Limitations

- **A/A presentation:** `reports/p2-report.md` §3 embeds a legacy 4-round A/A table (n=2 per side, underpowered; old-session `latency_p90` beyond noise there). The authoritative A/A test is the dedicated 12-round run in `reports/aa-report.md` / `compare/aa-*` (6 rounds per arm, halves + alternating; all metrics within noise).
- **Combined CPU/RSS:** `cpu_combined_mean` / `rss_all_mean` include target processes and the bench Python process (`host_pid=os.getpid()`), because old-session runs the old host in-process; both arms use the same accounting.
- **Phone latency definition:** phone latency is host timestamp → `releaseOutputBuffer`; true presentation (SurfaceFlinger/FrameTimeline) is not measured.
- **Difference statistic:** the compare diff is the median of paired differences (A−B); MDE uses registered floors and paired SD; "within noise" is not statistical equivalence (see A/A caveats).
- **Display/DPI note:** old-session imports the legacy host module inside the bench Python process, making it DPI-aware; logical monitor bounds read 2048x1280 instead of 2560x1600 while the physical mode stays 2560x1600@300 (`display.changed=false`). Recorded as `display_logical_bounds_changed_dpi_virtualization_only`.
- **Environment snapshot:** `env/environment.json` was captured at 21:20 (recording the 16:02 build `e2e7df…`); per-round actual exe hash is in each `round.json` (rust arms = `64b6af…`). `env/environment-final.json` is the pre-release refreshed snapshot (22:43, final wave2 `5F7894D4…` and rebuilt release).

- Phone `perf` lines are throttled (about every 2 s, sparser when unchanged); latency/net medians come from few lines. Some A/A metrics exceed the noise floor, so "within noise" is not statistical equivalence.
- Per-AU `fresh`, `enc_ms`, `t_stamp → t_send` exist only for Rust arms; old-session stamps at host read chunk, so no per-AU comparison. Native perf lines are every 5 s (P3 15 s window has 2–3 lines); P3 gdigrab has n=3.
- True presentation (SurfaceFlinger/FrameTimeline) is not measured; phone latency is the `releaseOutputBuffer` definition.

## 6. Reproduction

Raw round trees (with trace/logcat) stay on the author machine in `tools/tmp/stage5-bench-final/` (not committed). Example single-round recomputation:

```powershell
python tools/bench/stage5.py run --arm rust-session --round-index 1 --tag paired20 --out tools/tmp/stage5-bench-final/p2 --dx-app rust/target/debug/dx-app.exe --rect 0,0,2560,1600 --size 2560x1600 --fps 120 --duration 20 --warmup 5 --force-stop --no-session-launch --wake-after 1.5
```

Reports/comparisons were produced by `tools/tmp/stage5-bench-final/_build_reports.ps1` (`stage5.py report --out <dir> --aa`, then `stage5.py compare` per pair).
