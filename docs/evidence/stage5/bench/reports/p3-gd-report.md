# Stage 5 基准汇总报告 / Stage 5 bench summary report

- generated: 2026-12-18T14:09:57+00:00 (tool 1.0.0)
- out dir: tools\tmp\stage5-bench-final\p3\gd
- rounds: 6 (usable 6); arms: old-gdigrab, rust-gdigrab

## 1. 轮次 / Rounds

| 臂 Arm | 轮 Round | Tag | 状态 Status | 有效 Valid | FPS | fresh_ratio | 关键帧 Keyframes | 样本 Trace events | 目录 Dir |
|---|---|---|---|---|---|---|---|---|---|
| old-gdigrab | 1 | p3gd | ok | True | 120.00 | — | 15 | 0 | old-gdigrab-r01-p3gd |
| old-gdigrab | 2 | p3gd | ok | True | 119.13 | — | 14 | 0 | old-gdigrab-r02-p3gd |
| old-gdigrab | 3 | p3gd | ok | True | 120.40 | — | 15 | 0 | old-gdigrab-r03-p3gd |
| rust-gdigrab | 1 | p3gd | ok | True | 120.07 | — | 15 | 0 | rust-gdigrab-r01-p3gd |
| rust-gdigrab | 2 | p3gd | ok | True | 121.93 | — | 16 | 0 | rust-gdigrab-r02-p3gd |
| rust-gdigrab | 3 | p3gd | ok | True | 121.13 | — | 16 | 0 | rust-gdigrab-r03-p3gd |

## 2. A/B 对照（旧版 B vs 新版 A）/ A/B comparisons

### rust-gdigrab_vs_old-gdigrab

- A(new)=rust-gdigrab rounds=[1, 2, 3] dirs=rust-gdigrab-r01-p3gd, rust-gdigrab-r02-p3gd, rust-gdigrab-r03-p3gd
- B(old)=old-gdigrab rounds=[1, 2, 3] dirs=old-gdigrab-r01-p3gd, old-gdigrab-r02-p3gd, old-gdigrab-r03-p3gd
- pairing=index n_pairs=3; diff=A−B; MDE=max(2×SD_diff, floor); 95% CI percentile bootstrap (n_boot=10000); Wilcoxon two-sided; 判定/噪声内列同 compare 表。

| 指标 Metric | 旧版 B (均值±SD) | 新版 A (均值±SD) | 差值 A−B | 门限 MDE | 95% CI | Wilcoxon p | 判定 Decision |
|---|---|---|---|---|---|---|---|
| capture_fps_overall | 119.84 ± 0.6475 (CV 0.5%, n=3) | 121.04 ± 0.9365 (CV 0.8%, n=3) | 0.7333 | 2.850 | [0.06667, 2.800] | 0.25 | CI 排除 0 但 < 门限 / 是 (噪声内) |
| capture_fps_window_mean | 119.84 ± 0.6475 (CV 0.5%, n=3) | 121.04 ± 0.9365 (CV 0.8%, n=3) | 0.7333 | 2.850 | [0.06667, 2.800] | 0.25 | CI 排除 0 但 < 门限 / 是 (噪声内) |
| capture_fps_window_min | 113.33 ± 2.082 (CV 1.8%, n=3) | 117.00 ± 1.732 (CV 1.5%, n=3) | 4.000 | 3.055 | [2.000, 5.000] | 0.25 | 改善 ★ / 否 (超噪声) |
| capture_mbps_mean | 3.626 ± 0.106 (CV 2.9%, n=3) | 3.695 ± 0.2782 (CV 7.5%, n=3) | -0.00331 | 0.4063 | [-0.08868, 0.2981] | 1 | 不确定 / 是 (噪声内) |
| au_gap_p50_ms | 7.041 ± 0.3095 (CV 4.4%, n=3) | 7.054 ± 0.251 (CV 3.6%, n=3) | 0.027 | 1.000 | [-0.084, 0.096] | 0.75 | 不确定 / 是 (噪声内) |
| au_gap_p90_ms | 13.392 ± 0.6363 (CV 4.8%, n=3) | 12.772 ± 1.014 (CV 7.9%, n=3) | -0.664 | 2.000 | [-0.984, -0.211] | 0.25 | CI 排除 0 但 < 门限 / 是 (噪声内) |
| startup_ms | 1211.2 ± 0.2483 (CV 0.0%, n=3) | 1203.1 ± 0.2082 (CV 0.0%, n=3) | -8.387 | 200.00 | [-8.411, -7.624] | 0.25 | CI 排除 0 但 < 门限 / 是 (噪声内) |
| first_frame_ms | 1211.8 ± 0.09321 (CV 0.0%, n=3) | 1203.1 ± 0.2082 (CV 0.0%, n=3) | -8.681 | 200.00 | [-8.959, -8.422] | 0.25 | CI 排除 0 但 < 门限 / 是 (噪声内) |
| stop_ms | — | — | — | — | [—, —] | — | 数据不足 / — |
| gpu_util_mean | 17.690 ± 0.3633 (CV 2.1%, n=3) | 17.713 ± 0.3845 (CV 2.2%, n=3) | -0.06897 | 5.000 | [-0.06897, 0.2069] | 1 | 不确定 / 是 (噪声内) |
| gpu_mem_used_mean_mb | 1919.3 ± 10.505 (CV 0.5%, n=3) | 1914.5 ± 13.120 (CV 0.7%, n=3) | -0.2069 | 50.000 | [-19.310, 5.138] | 0.75 | 不确定 / 是 (噪声内) |
| gpu_power_mean_w | 21.206 ± 0.1562 (CV 0.7%, n=3) | 21.393 ± 0.08144 (CV 0.4%, n=3) | 0.1848 | 5.000 | [0.05241, 0.3241] | 0.25 | CI 排除 0 但 < 门限 / 是 (噪声内) |
| gpu_temp_max_c | 54.333 ± 0.5774 (CV 1.1%, n=3) | 54.333 ± 0.5774 (CV 1.1%, n=3) | 0 | 2.000 | [0, 0] | 1 | 不确定 / 是 (噪声内) |
| cpu_total_mean_pct | 358.90 ± 14.589 (CV 4.1%, n=3) | 367.69 ± 45.056 (CV 12.3%, n=3) | -3.145 | 101.54 | [-34.950, 64.467] | 1 | 不确定 / 是 (噪声内) |
| rss_total_mean_mb | 330.34 ± 6.492 (CV 2.0%, n=3) | 339.38 ± 5.868 (CV 1.7%, n=3) | 7.317 | 50.000 | [6.606, 13.215] | 0.25 | CI 排除 0 但 < 门限 / 是 (噪声内) |
| clock_resync_count | 0 ± 0 (CV —, n=3) | 0 ± 0 (CV —, n=3) | 0 | 0 | [0, 0] | 1 | 不确定 / 是 (噪声内) |

- summary: within_noise=14, beyond_noise=1, insufficient=1; beyond: capture_fps_window_min; regressions: —; improvements: capture_fps_window_min

## 3. A/A 噪声检验 / A/A noise checks

### old-gdigrab — method=halves; A=[1] B=[2]; noise_ok=False; beyond=—

| 指标 | A 均值±SD | B 均值±SD | 差值 A−B | MDE | 95% CI | 噪声内? | 判定 |
|---|---|---|---|---|---|---|---|
| capture_fps_overall | 120.00 ± — (CV —, n=1) | 119.13 ± — (CV —, n=1) | 0.8667 | — | [0.8667, 0.8667] | 重复不足 | CI 排除 0 但 < 门限 |
| capture_fps_window_mean | 120.00 ± — (CV —, n=1) | 119.13 ± — (CV —, n=1) | 0.8667 | — | [0.8667, 0.8667] | 重复不足 | CI 排除 0 但 < 门限 |
| capture_fps_window_min | 115.00 ± — (CV —, n=1) | 114.00 ± — (CV —, n=1) | 1.000 | — | [1.000, 1.000] | 重复不足 | CI 排除 0 但 < 门限 |
| capture_mbps_mean | 3.699 ± — (CV —, n=1) | 3.504 ± — (CV —, n=1) | 0.1949 | — | [0.1949, 0.1949] | 重复不足 | CI 排除 0 但 < 门限 |
| au_gap_p50_ms | 6.764 ± — (CV —, n=1) | 7.375 ± — (CV —, n=1) | -0.611 | — | [-0.611, -0.611] | 重复不足 | CI 排除 0 但 < 门限 |
| au_gap_p90_ms | 13.940 ± — (CV —, n=1) | 12.694 ± — (CV —, n=1) | 1.246 | — | [1.246, 1.246] | 重复不足 | CI 排除 0 但 < 门限 |
| startup_ms | 1211.3 ± — (CV —, n=1) | 1210.9 ± — (CV —, n=1) | 0.387 | — | [0.387, 0.387] | 重复不足 | CI 排除 0 但 < 门限 |
| first_frame_ms | 1211.9 ± — (CV —, n=1) | 1211.7 ± — (CV —, n=1) | 0.137 | — | [0.137, 0.137] | 重复不足 | CI 排除 0 但 < 门限 |
| stop_ms | 54.706 ± — (CV —, n=1) | 69.481 ± — (CV —, n=1) | -14.775 | — | [-14.775, -14.775] | 重复不足 | CI 排除 0 但 < 门限 |
| gpu_util_mean | 18.069 ± — (CV —, n=1) | 17.345 ± — (CV —, n=1) | 0.7241 | — | [0.7241, 0.7241] | 重复不足 | CI 排除 0 但 < 门限 |
| gpu_mem_used_mean_mb | 1907.2 ± — (CV —, n=1) | 1926.2 ± — (CV —, n=1) | -18.966 | — | [-18.966, -18.966] | 重复不足 | CI 排除 0 但 < 门限 |
| gpu_power_mean_w | 21.114 ± — (CV —, n=1) | 21.118 ± — (CV —, n=1) | -0.003103 | — | [-0.003103, -0.003103] | 重复不足 | CI 排除 0 但 < 门限 |
| gpu_temp_max_c | 54.000 ± — (CV —, n=1) | 54.000 ± — (CV —, n=1) | 0 | — | [0, 0] | 重复不足 | 不确定 |
| cpu_total_mean_pct | 355.73 ± — (CV —, n=1) | 346.16 ± — (CV —, n=1) | 9.570 | — | [9.570, 9.570] | 重复不足 | CI 排除 0 但 < 门限 |
| rss_total_mean_mb | 326.81 ± — (CV —, n=1) | 337.83 ± — (CV —, n=1) | -11.020 | — | [-11.020, -11.020] | 重复不足 | CI 排除 0 但 < 门限 |
| clock_resync_count | 0 ± — (CV —, n=1) | 0 ± — (CV —, n=1) | 0 | — | [0, 0] | 重复不足 | 不确定 |

### rust-gdigrab — method=halves; A=[1] B=[2]; noise_ok=False; beyond=—

| 指标 | A 均值±SD | B 均值±SD | 差值 A−B | MDE | 95% CI | 噪声内? | 判定 |
|---|---|---|---|---|---|---|---|
| capture_fps_overall | 120.07 ± — (CV —, n=1) | 121.93 ± — (CV —, n=1) | -1.867 | — | [-1.867, -1.867] | 重复不足 | CI 排除 0 但 < 门限 |
| capture_fps_window_mean | 120.07 ± — (CV —, n=1) | 121.93 ± — (CV —, n=1) | -1.867 | — | [-1.867, -1.867] | 重复不足 | CI 排除 0 但 < 门限 |
| capture_fps_window_min | 119.00 ± — (CV —, n=1) | 116.00 ± — (CV —, n=1) | 3.000 | — | [3.000, 3.000] | 重复不足 | CI 排除 0 但 < 门限 |
| capture_mbps_mean | 3.696 ± — (CV —, n=1) | 3.416 ± — (CV —, n=1) | 0.2803 | — | [0.2803, 0.2803] | 重复不足 | CI 排除 0 但 < 门限 |
| au_gap_p50_ms | 6.791 ± — (CV —, n=1) | 7.291 ± — (CV —, n=1) | -0.5 | — | [-0.5, -0.5] | 重复不足 | CI 排除 0 但 < 门限 |
| au_gap_p90_ms | 13.729 ± — (CV —, n=1) | 11.710 ± — (CV —, n=1) | 2.019 | — | [2.019, 2.019] | 重复不足 | CI 排除 0 但 < 门限 |
| startup_ms | 1202.9 ± — (CV —, n=1) | 1203.3 ± — (CV —, n=1) | -0.4 | — | [-0.4, -0.4] | 重复不足 | CI 排除 0 但 < 门限 |
| first_frame_ms | 1202.9 ± — (CV —, n=1) | 1203.3 ± — (CV —, n=1) | -0.4 | — | [-0.4, -0.4] | 重复不足 | CI 排除 0 但 < 门限 |
| gpu_util_mean | 18.000 ± — (CV —, n=1) | 17.276 ± — (CV —, n=1) | 0.7241 | — | [0.7241, 0.7241] | 重复不足 | CI 排除 0 但 < 门限 |
| gpu_mem_used_mean_mb | 1907.0 ± — (CV —, n=1) | 1906.9 ± — (CV —, n=1) | 0.1379 | — | [0.1379, 0.1379] | 重复不足 | CI 排除 0 但 < 门限 |
| gpu_power_mean_w | 21.299 ± — (CV —, n=1) | 21.442 ± — (CV —, n=1) | -0.1424 | — | [-0.1424, -0.1424] | 重复不足 | CI 排除 0 但 < 门限 |
| gpu_temp_max_c | 54.000 ± — (CV —, n=1) | 54.000 ± — (CV —, n=1) | 0 | — | [0, 0] | 重复不足 | 不确定 |
| cpu_total_mean_pct | 320.78 ± — (CV —, n=1) | 410.63 ± — (CV —, n=1) | -89.847 | — | [-89.847, -89.847] | 重复不足 | CI 排除 0 但 < 门限 |
| rss_total_mean_mb | 333.42 ± — (CV —, n=1) | 345.15 ± — (CV —, n=1) | -11.730 | — | [-11.730, -11.730] | 重复不足 | CI 排除 0 但 < 门限 |
| clock_resync_count | 0 ± — (CV —, n=1) | 0 ± — (CV —, n=1) | 0 | — | [0, 0] | 重复不足 | 不确定 |

## 4. 各臂指标聚合 / Per-arm aggregates (valid rounds)

| 指标 Metric | old-gdigrab mean±SD (n) | rust-gdigrab mean±SD (n) |
|---|---|---|
| capture_fps_window_mean | 119.84 ± 0.6475 (n=3) | 121.04 ± 0.9365 (n=3) |
| capture_fps_overall | 119.84 ± 0.6475 (n=3) | 121.04 ± 0.9365 (n=3) |
| capture_mbps_mean | 3.626 ± 0.106 (n=3) | 3.695 ± 0.2782 (n=3) |
| au_gap_p50_ms | 7.041 ± 0.3095 (n=3) | 7.054 ± 0.251 (n=3) |
| au_gap_p90_ms | 13.392 ± 0.6363 (n=3) | 12.772 ± 1.014 (n=3) |
| capture_keyframes | 14.667 ± 0.5774 (n=3) | 15.667 ± 0.5774 (n=3) |
| startup_ms | 1211.2 ± 0.2483 (n=3) | 1203.1 ± 0.2082 (n=3) |
| first_frame_ms | 1211.8 ± 0.09321 (n=3) | 1203.1 ± 0.2082 (n=3) |
| stop_ms | 59.282 ± 8.848 (n=3) | — |
| wall_ms | 19280.5 ± 10.148 (n=3) | 20302.2 ± 24.255 (n=3) |
| clock_resync_count | 0 ± 0 (n=3) | 0 ± 0 (n=3) |
| gpu_util_mean | 17.690 ± 0.3633 (n=3) | 17.713 ± 0.3845 (n=3) |
| gpu_power_mean_w | 21.206 ± 0.1562 (n=3) | 21.393 ± 0.08144 (n=3) |
| gpu_temp_max_c | 54.333 ± 0.5774 (n=3) | 54.333 ± 0.5774 (n=3) |
| cpu_total_mean_pct | 358.90 ± 14.589 (n=3) | 367.69 ± 45.056 (n=3) |
| rss_total_mean_mb | 330.34 ± 6.492 (n=3) | 339.38 ± 5.868 (n=3) |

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
