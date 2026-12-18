# Stage 5 基准汇总报告 / Stage 5 bench summary report

- generated: 2026-12-18T14:09:57+00:00 (tool 1.0.0)
- out dir: tools\tmp\stage5-bench-final\p3\dd
- rounds: 10 (usable 10); arms: old-ddagrab, rust-ddagrab

## 1. 轮次 / Rounds

| 臂 Arm | 轮 Round | Tag | 状态 Status | 有效 Valid | FPS | fresh_ratio | 关键帧 Keyframes | 样本 Trace events | 目录 Dir |
|---|---|---|---|---|---|---|---|---|---|
| old-ddagrab | 1 | p3dd | ok | True | 120.00 | — | 15 | 0 | old-ddagrab-r01-p3dd |
| old-ddagrab | 2 | p3dd | ok | True | 120.00 | — | 15 | 0 | old-ddagrab-r02-p3dd |
| old-ddagrab | 3 | p3dd | ok | True | 120.00 | — | 15 | 0 | old-ddagrab-r03-p3dd |
| old-ddagrab | 4 | p3dd | ok | True | 120.00 | — | 15 | 0 | old-ddagrab-r04-p3dd |
| old-ddagrab | 5 | p3dd | ok | True | 120.07 | — | 15 | 0 | old-ddagrab-r05-p3dd |
| rust-ddagrab | 1 | p3dd | ok | True | 120.07 | — | 15 | 0 | rust-ddagrab-r01-p3dd |
| rust-ddagrab | 2 | p3dd | ok | True | 120.00 | — | 15 | 0 | rust-ddagrab-r02-p3dd |
| rust-ddagrab | 3 | p3dd | ok | True | 119.93 | — | 15 | 0 | rust-ddagrab-r03-p3dd |
| rust-ddagrab | 4 | p3dd | ok | True | 120.00 | — | 15 | 0 | rust-ddagrab-r04-p3dd |
| rust-ddagrab | 5 | p3dd | ok | True | 119.93 | — | 15 | 0 | rust-ddagrab-r05-p3dd |

## 2. A/B 对照（旧版 B vs 新版 A）/ A/B comparisons

### rust-ddagrab_vs_old-ddagrab

- A(new)=rust-ddagrab rounds=[1, 2, 3, 4, 5] dirs=rust-ddagrab-r01-p3dd, rust-ddagrab-r02-p3dd, rust-ddagrab-r03-p3dd, rust-ddagrab-r04-p3dd, rust-ddagrab-r05-p3dd
- B(old)=old-ddagrab rounds=[1, 2, 3, 4, 5] dirs=old-ddagrab-r01-p3dd, old-ddagrab-r02-p3dd, old-ddagrab-r03-p3dd, old-ddagrab-r04-p3dd, old-ddagrab-r05-p3dd
- pairing=index n_pairs=5; diff=A−B; MDE=max(2×SD_diff, floor); 95% CI percentile bootstrap (n_boot=10000); Wilcoxon two-sided; 判定/噪声内列同 compare 表。

| 指标 Metric | 旧版 B (均值±SD) | 新版 A (均值±SD) | 差值 A−B | 门限 MDE | 95% CI | Wilcoxon p | 判定 Decision |
|---|---|---|---|---|---|---|---|
| capture_fps_overall | 120.01 ± 0.02981 (CV 0.0%, n=5) | 119.99 ± 0.05578 (CV 0.0%, n=5) | 0 | 0.5 | [-0.1333, 0.06667] | 0.5862 | 不确定 / 是 (噪声内) |
| capture_fps_window_mean | 120.01 ± 0.02981 (CV 0.0%, n=5) | 119.99 ± 0.05578 (CV 0.0%, n=5) | 0 | 0.5 | [-0.1333, 0.06667] | 0.5862 | 不确定 / 是 (噪声内) |
| capture_fps_window_min | 118.20 ± 0.4472 (CV 0.4%, n=5) | 118.40 ± 0.8944 (CV 0.8%, n=5) | 1.000 | 2.608 | [-2.000, 1.000] | 0.8501 | 不确定 / 是 (噪声内) |
| capture_mbps_mean | 3.964 ± 0.8652 (CV 21.8%, n=5) | 4.272 ± 1.106 (CV 25.9%, n=5) | 0.0341 | 3.447 | [-1.688, 3.070] | 0.8125 | 不确定 / 是 (噪声内) |
| au_gap_p50_ms | 3.854 ± 0.1068 (CV 2.8%, n=5) | 4.772 ± 1.429 (CV 29.9%, n=5) | 0.222 | 2.823 | [-0.117, 3.206] | 0.3125 | 不确定 / 是 (噪声内) |
| au_gap_p90_ms | 15.619 ± 0.3707 (CV 2.4%, n=5) | 15.506 ± 0.2562 (CV 1.7%, n=5) | -0.009 | 2.000 | [-0.512, 0.356] | 0.625 | 不确定 / 是 (噪声内) |
| startup_ms | 2627.8 ± 183.51 (CV 7.0%, n=5) | 1203.1 ± 0.5459 (CV 0.0%, n=5) | -1428.0 | 367.03 | [-1660.5, -1232.4] | 0.0625 | 改善 ★ / 否 (超噪声) |
| first_frame_ms | 2628.2 ± 183.45 (CV 7.0%, n=5) | 1203.1 ± 0.5459 (CV 0.0%, n=5) | -1428.5 | 366.91 | [-1661.0, -1233.0] | 0.0625 | 改善 ★ / 否 (超噪声) |
| stop_ms | — | — | — | — | [—, —] | — | 数据不足 / — |
| gpu_util_mean | 14.878 ± 0.2481 (CV 1.7%, n=5) | 14.869 ± 0.2619 (CV 1.8%, n=5) | -0.1034 | 5.000 | [-0.1851, 0.3448] | 0.8125 | 不确定 / 是 (噪声内) |
| gpu_mem_used_mean_mb | 1880.2 ± 5.959 (CV 0.3%, n=5) | 1884.2 ± 13.385 (CV 0.7%, n=5) | 1.000 | 50.000 | [-16.414, 33.897] | 0.8125 | 不确定 / 是 (噪声内) |
| gpu_power_mean_w | 22.175 ± 0.2979 (CV 1.3%, n=5) | 22.064 ± 0.403 (CV 1.8%, n=5) | -0.2021 | 5.000 | [-0.5333, 0.4607] | 0.4375 | 不确定 / 是 (噪声内) |
| gpu_temp_max_c | 54.200 ± 0.4472 (CV 0.8%, n=5) | 54.400 ± 0.5477 (CV 1.0%, n=5) | 0 | 2.000 | [0, 1.000] | 1 | 不确定 / 是 (噪声内) |
| cpu_total_mean_pct | 11.514 ± 2.381 (CV 20.7%, n=5) | 13.117 ± 2.584 (CV 19.7%, n=5) | 1.938 | 5.349 | [-1.413, 5.237] | 0.3125 | 不确定 / 是 (噪声内) |
| rss_total_mean_mb | 152.55 ± 0.1526 (CV 0.1%, n=5) | 159.83 ± 0.3028 (CV 0.2%, n=5) | 7.182 | 50.000 | [6.880, 7.965] | 0.0625 | CI 排除 0 但 < 门限 / 是 (噪声内) |
| clock_resync_count | 0 ± 0 (CV —, n=5) | 0 ± 0 (CV —, n=5) | 0 | 0 | [0, 0] | 1 | 不确定 / 是 (噪声内) |

- summary: within_noise=13, beyond_noise=2, insufficient=1; beyond: startup_ms, first_frame_ms; regressions: —; improvements: startup_ms, first_frame_ms

## 3. A/A 噪声检验 / A/A noise checks

### old-ddagrab — method=halves; A=[1, 2] B=[3, 4]; noise_ok=True; beyond=—

| 指标 | A 均值±SD | B 均值±SD | 差值 A−B | MDE | 95% CI | 噪声内? | 判定 |
|---|---|---|---|---|---|---|---|
| capture_fps_overall | 120.00 ± 0 (CV 0.0%, n=2) | 120.00 ± 0 (CV 0.0%, n=2) | 0 | 0.5 | [0, 0] | 是 (噪声内) | 不确定 |
| capture_fps_window_mean | 120.00 ± 0 (CV 0.0%, n=2) | 120.00 ± 0 (CV 0.0%, n=2) | 0 | 0.5 | [0, 0] | 是 (噪声内) | 不确定 |
| capture_fps_window_min | 118.00 ± 0 (CV 0.0%, n=2) | 118.50 ± 0.7071 (CV 0.6%, n=2) | -0.5 | 1.414 | [-1.000, 0] | 是 (噪声内) | 不确定 |
| capture_mbps_mean | 3.666 ± 0.316 (CV 8.6%, n=2) | 4.291 ± 1.581 (CV 36.8%, n=2) | -0.625 | 3.794 | [-1.966, 0.7164] | 是 (噪声内) | 不确定 |
| au_gap_p50_ms | 3.869 ± 0.1909 (CV 4.9%, n=2) | 3.875 ± 0.05162 (CV 1.3%, n=2) | -0.0055 | 1.000 | [-0.177, 0.166] | 是 (噪声内) | 不确定 |
| au_gap_p90_ms | 15.732 ± 0.03394 (CV 0.2%, n=2) | 15.409 ± 0.6307 (CV 4.1%, n=2) | 0.323 | 2.000 | [-0.147, 0.793] | 是 (噪声内) | 不确定 |
| startup_ms | 2662.1 ± 284.53 (CV 10.7%, n=2) | 2689.7 ± 81.454 (CV 3.0%, n=2) | -27.538 | 406.16 | [-171.14, 116.06] | 是 (噪声内) | 不确定 |
| first_frame_ms | 2662.6 ± 284.54 (CV 10.7%, n=2) | 2690.1 ± 81.299 (CV 3.0%, n=2) | -27.491 | 406.49 | [-171.21, 116.22] | 是 (噪声内) | 不确定 |
| stop_ms | 71.099 ± 4.097 (CV 5.8%, n=2) | 64.466 ± 2.278 (CV 3.5%, n=2) | 6.632 | 200.00 | [2.125, 11.140] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| gpu_util_mean | 15.085 ± 0.02601 (CV 0.2%, n=2) | 14.793 ± 0.2926 (CV 2.0%, n=2) | 0.292 | 5.000 | [0.06667, 0.5172] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| gpu_mem_used_mean_mb | 1882.5 ± 1.761 (CV 0.1%, n=2) | 1877.5 ± 10.655 (CV 0.6%, n=2) | 4.944 | 50.000 | [-3.836, 13.724] | 是 (噪声内) | 不确定 |
| gpu_power_mean_w | 22.376 ± 0.167 (CV 0.7%, n=2) | 22.104 ± 0.4099 (CV 1.9%, n=2) | 0.2718 | 5.000 | [-0.1361, 0.6797] | 是 (噪声内) | 不确定 |
| gpu_temp_max_c | 54.500 ± 0.7071 (CV 1.3%, n=2) | 54.000 ± 0 (CV 0.0%, n=2) | 0.5 | 2.000 | [0, 1.000] | 是 (噪声内) | 不确定 |
| cpu_total_mean_pct | 10.461 ± 3.558 (CV 34.0%, n=2) | 13.129 ± 1.147 (CV 8.7%, n=2) | -2.669 | 9.411 | [-5.996, 0.6586] | 是 (噪声内) | 不确定 |
| rss_total_mean_mb | 152.63 ± 0.07396 (CV 0.0%, n=2) | 152.39 ± 0.04419 (CV 0.0%, n=2) | 0.2441 | 50.000 | [0.1606, 0.3277] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| clock_resync_count | 0 ± 0 (CV —, n=2) | 0 ± 0 (CV —, n=2) | 0 | 0 | [0, 0] | 是 (噪声内) | 不确定 |

### rust-ddagrab — method=halves; A=[1, 2] B=[3, 4]; noise_ok=False; beyond=capture_fps_window_min

| 指标 | A 均值±SD | B 均值±SD | 差值 A−B | MDE | 95% CI | 噪声内? | 判定 |
|---|---|---|---|---|---|---|---|
| capture_fps_overall | 120.03 ± 0.04714 (CV 0.0%, n=2) | 119.97 ± 0.04714 (CV 0.0%, n=2) | 0.06667 | 0.5 | [0, 0.1333] | 是 (噪声内) | 不确定 |
| capture_fps_window_mean | 120.03 ± 0.04714 (CV 0.0%, n=2) | 119.97 ± 0.04714 (CV 0.0%, n=2) | 0.06667 | 0.5 | [0, 0.1333] | 是 (噪声内) | 不确定 |
| capture_fps_window_min | 119.00 ± 0 (CV 0.0%, n=2) | 117.50 ± 0.7071 (CV 0.6%, n=2) | 1.500 | 1.414 | [1.000, 2.000] | 否 (超噪声) | 改善 ★ |
| capture_mbps_mean | 3.810 ± 0.1603 (CV 4.2%, n=2) | 4.982 ± 1.783 (CV 35.8%, n=2) | -1.172 | 3.246 | [-2.319, -0.02384] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| au_gap_p50_ms | 3.772 ± 0.1619 (CV 4.3%, n=2) | 5.588 ± 2.162 (CV 38.7%, n=2) | -1.816 | 4.647 | [-3.459, -0.173] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| au_gap_p90_ms | 15.785 ± 0.05374 (CV 0.3%, n=2) | 15.331 ± 0.01697 (CV 0.1%, n=2) | 0.454 | 2.000 | [0.428, 0.48] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| startup_ms | 1202.9 ± 0.1414 (CV 0.0%, n=2) | 1203.5 ± 0.7778 (CV 0.1%, n=2) | -0.65 | 200.00 | [-1.100, -0.2] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| first_frame_ms | 1202.9 ± 0.1414 (CV 0.0%, n=2) | 1203.5 ± 0.7778 (CV 0.1%, n=2) | -0.65 | 200.00 | [-1.100, -0.2] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| gpu_util_mean | 15.034 ± 0.1951 (CV 1.3%, n=2) | 14.914 ± 0.02438 (CV 0.2%, n=2) | 0.1207 | 5.000 | [0, 0.2414] | 是 (噪声内) | 不确定 |
| gpu_mem_used_mean_mb | 1876.4 ± 12.923 (CV 0.7%, n=2) | 1895.0 ± 12.606 (CV 0.7%, n=2) | -18.534 | 51.058 | [-36.586, -0.4828] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| gpu_power_mean_w | 22.156 ± 0.1924 (CV 0.9%, n=2) | 22.314 ± 0.05535 (CV 0.2%, n=2) | -0.1583 | 5.000 | [-0.3334, 0.0169] | 是 (噪声内) | 不确定 |
| gpu_temp_max_c | 54.500 ± 0.7071 (CV 1.3%, n=2) | 54.500 ± 0.7071 (CV 1.3%, n=2) | 0 | 2.828 | [-1.000, 1.000] | 是 (噪声内) | 不确定 |
| cpu_total_mean_pct | 11.588 ± 1.163 (CV 10.0%, n=2) | 15.041 ± 3.555 (CV 23.6%, n=2) | -3.453 | 5.000 | [-5.145, -1.761] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| rss_total_mean_mb | 159.59 ± 0.03629 (CV 0.0%, n=2) | 160.04 ± 0.4057 (CV 0.3%, n=2) | -0.445 | 50.000 | [-0.7575, -0.1324] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| clock_resync_count | 0 ± 0 (CV —, n=2) | 0 ± 0 (CV —, n=2) | 0 | 0 | [0, 0] | 是 (噪声内) | 不确定 |

## 4. 各臂指标聚合 / Per-arm aggregates (valid rounds)

| 指标 Metric | old-ddagrab mean±SD (n) | rust-ddagrab mean±SD (n) |
|---|---|---|
| capture_fps_window_mean | 120.01 ± 0.02981 (n=5) | 119.99 ± 0.05578 (n=5) |
| capture_fps_overall | 120.01 ± 0.02981 (n=5) | 119.99 ± 0.05578 (n=5) |
| capture_mbps_mean | 3.964 ± 0.8652 (n=5) | 4.272 ± 1.106 (n=5) |
| au_gap_p50_ms | 3.854 ± 0.1068 (n=5) | 4.772 ± 1.429 (n=5) |
| au_gap_p90_ms | 15.619 ± 0.3707 (n=5) | 15.506 ± 0.2562 (n=5) |
| capture_keyframes | 15.000 ± 0 (n=5) | 15.000 ± 0 (n=5) |
| startup_ms | 2627.8 ± 183.51 (n=5) | 1203.1 ± 0.5459 (n=5) |
| first_frame_ms | 2628.2 ± 183.45 (n=5) | 1203.1 ± 0.5459 (n=5) |
| stop_ms | 68.220 ± 4.177 (n=5) | — |
| wall_ms | 20713.6 ± 180.51 (n=5) | 20313.7 ± 18.421 (n=5) |
| clock_resync_count | 0 ± 0 (n=5) | 0 ± 0 (n=5) |
| gpu_util_mean | 14.878 ± 0.2481 (n=5) | 14.869 ± 0.2619 (n=5) |
| gpu_power_mean_w | 22.175 ± 0.2979 (n=5) | 22.064 ± 0.403 (n=5) |
| gpu_temp_max_c | 54.200 ± 0.4472 (n=5) | 54.400 ± 0.5477 (n=5) |
| cpu_total_mean_pct | 11.514 ± 2.381 (n=5) | 13.117 ± 2.584 (n=5) |
| rss_total_mean_mb | 152.55 ± 0.1526 (n=5) | 159.83 ± 0.3028 (n=5) |

## 5. 警告、有效性、限制 / Warnings, validity, limitations
- LIMITATION (口径): CPU%/RSS 为 combined 口径——目标进程（DroidCapture.exe/ffmpeg.exe/dx-app.exe）+ bench Python 进程（旧版 host 与 bench 同进程运行）；旧/新臂按同一口径可比较，但不等同于仅测 dx-app。
- LIMITATION (上屏): 手机延迟是 host 时间戳→`releaseOutputBuffer` 的定义，不是 SurfaceFlinger/FrameTimeline 真上屏；未测真 present。
- LIMITATION (统计): 表格差值列报告的是配对差（A−B）的中位数（compare 的 diff 口径）；均值±SD 另列；MDE 按 §阶段0 预注册门限与配对 SD 判定。
- LIMITATION (显示): 旧版 old-session 臂导入旧 host 模块使 Python 变 DPI-aware，逻辑显示器读数由 2048x1280 变 2560x1600（物理模式始终 2560x1600@300，display.changed=false）；不影响采集/编码/延迟结论，已在轮次 note/warning 标注。
- LIMITATION (环境快照): `env/environment.json` 采集于 21:20（早于 bench 臂实际使用的 21:34 `64b6af…` 构建），每轮实际 dx-app 哈希见 `round.json`；`env/environment-final.json` 为发布前刷新快照（22:43，最终 wave2 构建 `5F7894D4…` 与重建 release）。

- LIMITATION: old-* arms: 旧 Capture 不暴露逐 AU 的 fresh/enc_ms，fresh_ratio、enc_ms_* 为空（数据不足）；用 native-direct 或 rust-* 的逐 AU 指标对照。
- LIMITATION: old-* arms: 每 AU 的 t_stamp 是 host.Capture reader 读到 stdout chunk 的时刻（同 chunk 同 stamp），不是编码完成时刻；只能作到达节奏/字节/keyframe 与 native perf 窗口的对照。
- LIMITATION: A/A 噪声: 组由同一 arm 的轮次对半分（或奇偶交替）；n<5 时 MDE 由预注册 floor 主导，'噪声内' 的功效有限。
- LIMITATION: MDE = max(2*SD_diff, floor)：SD_diff 为轮级配对差值(A−B)的样本 SD(n−1)；非配对时为 sqrt(SD_a^2+SD_b^2)。floor 见 stage5_metrics.MDE_FLOORS（审计 §10.5）。
- LIMITATION: A/B 配对默认按 round_index（每臂每 index 一轮，按序）；round_index 集合不同则退回按排序配对并给出 warning；--paired none 为独立样本比较。
- LIMITATION: rust 臂 window 以 trace 首个 capture 的 t_stamp 为 anchor + warmup；dx-app 单调时钟若为进程相对时间则 python 时间 = t_launch + trace_t（映射误差为进程启动+时钟初始化，毫秒~几十毫秒级）。
- LIMITATION: GPU 占用经 nvidia-smi 采样（默认 0.5 s），无 nvidia-smi 时 gpu=null；CPU% 单核为 100%，可 >100；RSS 为 working set 采样。
- LIMITATION: native-direct 延迟为估计下界: offset = min(t_stamp - native_t_out) 把最优一次 stdout 收包延迟归零; t_enc_done_est = native_t_out + offset; enc_start_est = t_enc_done_est - enc_ms; 不含 socket send; raw stamp-t_out 分位见 capture_meta.raw_stamp_minus_t_out_us。
- LIMITATION: rust-session 的 phone 指标来自 adb logcat DroidExtend:V 的 perf 行，按 python 收包时间入窗；phone_window_us 与真实会话时钟有收包延迟级偏差；未启用 logcat 时 phone=null。
- LIMITATION: compare/report 只使用 valid==true 的轮次（--include-invalid 可纳入 invalid 轮次）；failed 轮次永不参与统计。
