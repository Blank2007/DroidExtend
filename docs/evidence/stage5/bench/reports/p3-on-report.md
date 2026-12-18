# Stage 5 基准汇总报告 / Stage 5 bench summary report

- generated: 2026-12-18T14:09:58+00:00 (tool 1.0.0)
- out dir: tools\tmp\stage5-bench-final\p3\on
- rounds: 10 (usable 10); arms: old-native, rust-native

## 1. 轮次 / Rounds

| 臂 Arm | 轮 Round | Tag | 状态 Status | 有效 Valid | FPS | fresh_ratio | 关键帧 Keyframes | 样本 Trace events | 目录 Dir |
|---|---|---|---|---|---|---|---|---|---|
| old-native | 1 | p3on | ok | True | 120.00 | — | 0 | 0 | old-native-r01-p3on |
| old-native | 2 | p3on | ok | True | 120.00 | — | 0 | 0 | old-native-r02-p3on |
| old-native | 3 | p3on | ok | True | 120.00 | — | 0 | 0 | old-native-r03-p3on |
| old-native | 4 | p3on | ok | True | 120.00 | — | 0 | 0 | old-native-r04-p3on |
| old-native | 5 | p3on | ok | True | 120.00 | — | 0 | 0 | old-native-r05-p3on |
| rust-native | 1 | p3on | ok | True | 120.07 | 0.9822 | 0 | 0 | rust-native-r01-p3on |
| rust-native | 2 | p3on | ok | True | 120.00 | 0.9872 | 0 | 0 | rust-native-r02-p3on |
| rust-native | 3 | p3on | ok | True | 120.00 | 0.9900 | 0 | 0 | rust-native-r03-p3on |
| rust-native | 4 | p3on | ok | True | 120.00 | 0.9950 | 0 | 0 | rust-native-r04-p3on |
| rust-native | 5 | p3on | ok | True | 120.00 | 0.9883 | 0 | 0 | rust-native-r05-p3on |

## 2. A/B 对照（旧版 B vs 新版 A）/ A/B comparisons

### rust-native_vs_old-native

- A(new)=rust-native rounds=[1, 2, 3, 4, 5] dirs=rust-native-r01-p3on, rust-native-r02-p3on, rust-native-r03-p3on, rust-native-r04-p3on, rust-native-r05-p3on
- B(old)=old-native rounds=[1, 2, 3, 4, 5] dirs=old-native-r01-p3on, old-native-r02-p3on, old-native-r03-p3on, old-native-r04-p3on, old-native-r05-p3on
- pairing=index n_pairs=5; diff=A−B; MDE=max(2×SD_diff, floor); 95% CI percentile bootstrap (n_boot=10000); Wilcoxon two-sided; 判定/噪声内列同 compare 表。

| 指标 Metric | 旧版 B (均值±SD) | 新版 A (均值±SD) | 差值 A−B | 门限 MDE | 95% CI | Wilcoxon p | 判定 Decision |
|---|---|---|---|---|---|---|---|
| capture_fps_overall | 120.00 ± 0 (CV 0.0%, n=5) | 120.01 ± 0.02981 (CV 0.0%, n=5) | 0 | 0.5 | [0, 0.06667] | 1 | 不确定 / 是 (噪声内) |
| capture_fps_window_mean | 120.00 ± 0 (CV 0.0%, n=5) | 120.01 ± 0.02981 (CV 0.0%, n=5) | 0 | 0.5 | [0, 0.06667] | 1 | 不确定 / 是 (噪声内) |
| capture_fps_window_min | 120.00 ± 0 (CV 0.0%, n=5) | 119.80 ± 0.4472 (CV 0.4%, n=5) | 0 | 0.8944 | [-1.000, 0] | 1 | 不确定 / 是 (噪声内) |
| capture_mbps_mean | 1.240 ± 0.1838 (CV 14.8%, n=5) | 1.200 ± 0.1305 (CV 10.9%, n=5) | 0.0434 | 0.4985 | [-0.3477, 0.2101] | 0.8125 | 不确定 / 是 (噪声内) |
| fresh_ratio | — | — | — | — | [—, —] | — | 数据不足 / — |
| repeats_max | — | — | — | — | [—, —] | — | 数据不足 / — |
| au_gap_p50_ms | 8.334 ± 0.01021 (CV 0.1%, n=5) | 8.317 ± 0.009274 (CV 0.1%, n=5) | -0.015 | 1.000 | [-0.04, 0.007] | 0.125 | 不确定 / 是 (噪声内) |
| au_gap_p90_ms | 9.177 ± 0.06209 (CV 0.7%, n=5) | 9.142 ± 0.07435 (CV 0.8%, n=5) | -0.072 | 2.000 | [-0.168, 0.081] | 0.4375 | 不确定 / 是 (噪声内) |
| enc_ms_p50 | — | — | — | — | [—, —] | — | 数据不足 / — |
| enc_ms_p90 | — | — | — | — | [—, —] | — | 数据不足 / — |
| enc_ms_p99 | — | — | — | — | [—, —] | — | 数据不足 / — |
| enc_ms_max | — | — | — | — | [—, —] | — | 数据不足 / — |
| native_perf_enc_p50_ms_median | 2.322 ± 0.01095 (CV 0.5%, n=5) | 2.366 ± 0.09813 (CV 4.1%, n=5) | 0.04 | 1.000 | [-0.05, 0.18] | 0.4375 | 不确定 / 是 (噪声内) |
| native_perf_enc_p90_ms_median | 2.808 ± 0.03701 (CV 1.3%, n=5) | 2.778 ± 0.03114 (CV 1.1%, n=5) | -0.04 | 2.000 | [-0.09, 0.03] | 0.3125 | 不确定 / 是 (噪声内) |
| native_perf_enc_max_ms_max | 3.956 ± 0.1888 (CV 4.8%, n=5) | 4.664 ± 1.601 (CV 34.3%, n=5) | -0.02 | 3.000 | [-0.11, 3.300] | 0.8125 | 不确定 / 是 (噪声内) |
| acq_gap_p50_ms | 8.352 ± 0.008367 (CV 0.1%, n=5) | 8.350 ± 0.01 (CV 0.1%, n=5) | -0.01 | 1.000 | [-0.02, 0.02] | 0.8902 | 不确定 / 是 (噪声内) |
| startup_ms | 1276.7 ± 15.490 (CV 1.2%, n=5) | 1253.4 ± 5.633 (CV 0.4%, n=5) | -31.996 | 200.00 | [-46.471, 0.357] | 0.125 | 不确定 / 是 (噪声内) |
| first_frame_ms | 1280.8 ± 15.453 (CV 1.2%, n=5) | 1253.4 ± 5.633 (CV 0.4%, n=5) | -35.955 | 200.00 | [-50.942, -3.437] | 0.0625 | CI 排除 0 但 < 门限 / 是 (噪声内) |
| stop_ms | — | — | — | — | [—, —] | — | 数据不足 / — |
| stamp_minus_enc_done_p50_ms | — | — | — | — | [—, —] | — | 数据不足 / — |
| enc_start_to_stamp_p50_ms | — | — | — | — | [—, —] | — | 数据不足 / — |
| gpu_util_mean | 14.814 ± 0.07555 (CV 0.5%, n=5) | 15.007 ± 0.3078 (CV 2.1%, n=5) | 0.06897 | 5.000 | [-0.1724, 0.6207] | 0.3125 | 不确定 / 是 (噪声内) |
| gpu_mem_used_mean_mb | 1794.2 ± 4.404 (CV 0.2%, n=5) | 1796.0 ± 6.969 (CV 0.4%, n=5) | 2.552 | 50.000 | [-7.517, 7.310] | 0.625 | 不确定 / 是 (噪声内) |
| gpu_power_mean_w | 21.524 ± 0.09691 (CV 0.5%, n=5) | 21.637 ± 0.3562 (CV 1.6%, n=5) | 0.008621 | 5.000 | [-0.4386, 0.5266] | 0.625 | 不确定 / 是 (噪声内) |
| gpu_temp_max_c | 53.400 ± 0.5477 (CV 1.0%, n=5) | 53.600 ± 0.5477 (CV 1.0%, n=5) | 0 | 2.000 | [-1.000, 1.000] | 0.7728 | 不确定 / 是 (噪声内) |
| cpu_total_mean_pct | 9.884 ± 2.232 (CV 22.6%, n=5) | 14.120 ± 2.814 (CV 19.9%, n=5) | 3.252 | 5.000 | [2.005, 7.223] | 0.0625 | CI 排除 0 但 < 门限 / 是 (噪声内) |
| rss_total_mean_mb | 86.617 ± 0.175 (CV 0.2%, n=5) | 94.649 ± 0.2031 (CV 0.2%, n=5) | 8.055 | 50.000 | [7.729, 8.274] | 0.0625 | CI 排除 0 但 < 门限 / 是 (噪声内) |
| dropped | 0 ± 0 (CV —, n=5) | 0 ± 0 (CV —, n=5) | 0 | 1.000 | [0, 0] | 1 | 不确定 / 是 (噪声内) |
| clock_resync_count | 0 ± 0 (CV —, n=5) | 0 ± 0 (CV —, n=5) | 0 | 0 | [0, 0] | 1 | 不确定 / 是 (噪声内) |

- summary: within_noise=20, beyond_noise=0, insufficient=9; beyond: —; regressions: —; improvements: —

## 3. A/A 噪声检验 / A/A noise checks

### old-native — method=halves; A=[1, 2] B=[3, 4]; noise_ok=False; beyond=capture_mbps_mean

| 指标 | A 均值±SD | B 均值±SD | 差值 A−B | MDE | 95% CI | 噪声内? | 判定 |
|---|---|---|---|---|---|---|---|
| capture_fps_overall | 120.00 ± 0 (CV 0.0%, n=2) | 120.00 ± 0 (CV 0.0%, n=2) | 0 | 0.5 | [0, 0] | 是 (噪声内) | 不确定 |
| capture_fps_window_mean | 120.00 ± 0 (CV 0.0%, n=2) | 120.00 ± 0 (CV 0.0%, n=2) | 0 | 0.5 | [0, 0] | 是 (噪声内) | 不确定 |
| capture_fps_window_min | 120.00 ± 0 (CV 0.0%, n=2) | 120.00 ± 0 (CV 0.0%, n=2) | 0 | 0.5 | [0, 0] | 是 (噪声内) | 不确定 |
| capture_mbps_mean | 1.084 ± 0.06329 (CV 5.8%, n=2) | 1.434 ± 0.02829 (CV 2.0%, n=2) | -0.3505 | 0.1831 | [-0.4153, -0.2858] | 否 (超噪声) | 退化 ★ |
| au_gap_p50_ms | 8.341 ± 0.009192 (CV 0.1%, n=2) | 8.325 ± 0.007778 (CV 0.1%, n=2) | 0.016 | 1.000 | [0.015, 0.017] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| au_gap_p90_ms | 9.206 ± 0.06152 (CV 0.7%, n=2) | 9.195 ± 0.01061 (CV 0.1%, n=2) | 0.01 | 2.000 | [-0.041, 0.061] | 是 (噪声内) | 不确定 |
| native_perf_enc_p50_ms_median | 2.330 ± 0 (CV 0.0%, n=2) | 2.310 ± 0 (CV 0.0%, n=2) | 0.02 | 1.000 | [0.02, 0.02] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| native_perf_enc_p90_ms_median | 2.800 ± 0.02828 (CV 1.0%, n=2) | 2.840 ± 0.01414 (CV 0.5%, n=2) | -0.04 | 2.000 | [-0.05, -0.03] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| native_perf_enc_max_ms_max | 4.030 ± 0.07071 (CV 1.8%, n=2) | 4.005 ± 0.2475 (CV 6.2%, n=2) | 0.025 | 3.000 | [-0.1, 0.15] | 是 (噪声内) | 不确定 |
| acq_gap_p50_ms | 8.355 ± 0.007071 (CV 0.1%, n=2) | 8.345 ± 0.007071 (CV 0.1%, n=2) | 0.01 | 1.000 | [0, 0.02] | 是 (噪声内) | 不确定 |
| startup_ms | 1288.4 ± 9.811 (CV 0.8%, n=2) | 1260.7 ± 1.312 (CV 0.1%, n=2) | 27.763 | 200.00 | [21.753, 33.772] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| first_frame_ms | 1292.6 ± 10.173 (CV 0.8%, n=2) | 1264.9 ± 1.995 (CV 0.2%, n=2) | 27.701 | 200.00 | [21.918, 33.483] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| stop_ms | 43.034 ± 0.4646 (CV 1.1%, n=2) | 47.358 ± 1.592 (CV 3.4%, n=2) | -4.325 | 200.00 | [-5.122, -3.528] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| gpu_util_mean | 14.862 ± 0.09753 (CV 0.7%, n=2) | 14.810 ± 0.02438 (CV 0.2%, n=2) | 0.05172 | 5.000 | [-0.03448, 0.1379] | 是 (噪声内) | 不确定 |
| gpu_mem_used_mean_mb | 1792.8 ± 5.315 (CV 0.3%, n=2) | 1797.4 ± 3.462 (CV 0.2%, n=2) | -4.690 | 50.000 | [-10.897, 1.517] | 是 (噪声内) | 不确定 |
| gpu_power_mean_w | 21.593 ± 0.1309 (CV 0.6%, n=2) | 21.494 ± 0.05242 (CV 0.2%, n=2) | 0.09931 | 5.000 | [-0.03034, 0.229] | 是 (噪声内) | 不确定 |
| gpu_temp_max_c | 54.000 ± 0 (CV 0.0%, n=2) | 53.000 ± 0 (CV 0.0%, n=2) | 1.000 | 2.000 | [1.000, 1.000] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| cpu_total_mean_pct | 11.481 ± 2.232 (CV 19.4%, n=2) | 7.957 ± 1.408 (CV 17.7%, n=2) | 3.524 | 7.280 | [0.9499, 6.097] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| rss_total_mean_mb | 86.580 ± 0.04715 (CV 0.1%, n=2) | 86.638 ± 0.3402 (CV 0.4%, n=2) | -0.05731 | 50.000 | [-0.3312, 0.2166] | 是 (噪声内) | 不确定 |
| dropped | 0 ± 0 (CV —, n=2) | 0 ± 0 (CV —, n=2) | 0 | 1.000 | [0, 0] | 是 (噪声内) | 不确定 |
| clock_resync_count | 0 ± 0 (CV —, n=2) | 0 ± 0 (CV —, n=2) | 0 | 0 | [0, 0] | 是 (噪声内) | 不确定 |

### rust-native — method=halves; A=[1, 2] B=[3, 4]; noise_ok=True; beyond=—

| 指标 | A 均值±SD | B 均值±SD | 差值 A−B | MDE | 95% CI | 噪声内? | 判定 |
|---|---|---|---|---|---|---|---|
| capture_fps_overall | 120.03 ± 0.04714 (CV 0.0%, n=2) | 120.00 ± 0 (CV 0.0%, n=2) | 0.03333 | 0.5 | [0, 0.06667] | 是 (噪声内) | 不确定 |
| capture_fps_window_mean | 120.03 ± 0.04714 (CV 0.0%, n=2) | 120.00 ± 0 (CV 0.0%, n=2) | 0.03333 | 0.5 | [0, 0.06667] | 是 (噪声内) | 不确定 |
| capture_fps_window_min | 119.50 ± 0.7071 (CV 0.6%, n=2) | 120.00 ± 0 (CV 0.0%, n=2) | -0.5 | 1.414 | [-1.000, 0] | 是 (噪声内) | 不确定 |
| capture_mbps_mean | 1.182 ± 0.1409 (CV 11.9%, n=2) | 1.132 ± 0.09259 (CV 8.2%, n=2) | 0.05001 | 0.467 | [-0.1151, 0.2151] | 是 (噪声内) | 不确定 |
| fresh_ratio | 0.9847 ± 0.003529 (CV 0.4%, n=2) | 0.9925 ± 0.003536 (CV 0.4%, n=2) | -0.007773 | 0.02 | [-0.007778, -0.007768] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| repeats_max | 1.000 ± 0 (CV 0.0%, n=2) | 2.000 ± 1.414 (CV 70.7%, n=2) | -1.000 | 2.828 | [-2.000, 0] | 是 (噪声内) | 不确定 |
| au_gap_p50_ms | 8.317 ± 0.01273 (CV 0.2%, n=2) | 8.322 ± 0.007778 (CV 0.1%, n=2) | -0.0045 | 1.000 | [-0.008, -0.001] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| au_gap_p90_ms | 9.204 ± 0.03748 (CV 0.4%, n=2) | 9.070 ± 0.0502 (CV 0.6%, n=2) | 0.133 | 2.000 | [0.071, 0.195] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| enc_ms_p50 | 2.365 ± 0.06364 (CV 2.7%, n=2) | 2.345 ± 0.03536 (CV 1.5%, n=2) | 0.02 | 1.000 | [-0.05, 0.09] | 是 (噪声内) | 不确定 |
| enc_ms_p90 | 2.830 ± 0.01414 (CV 0.5%, n=2) | 2.780 ± 0.01414 (CV 0.5%, n=2) | 0.05 | 2.000 | [0.03, 0.07] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| enc_ms_p99 | 3.670 ± 0.09899 (CV 2.7%, n=2) | 3.435 ± 0.1061 (CV 3.1%, n=2) | 0.235 | 3.000 | [0.09, 0.38] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| enc_ms_max | 4.085 ± 0.0495 (CV 1.2%, n=2) | 5.600 ± 2.659 (CV 47.5%, n=2) | -1.515 | 5.218 | [-3.360, 0.33] | 是 (噪声内) | 不确定 |
| native_perf_enc_p50_ms_median | 2.355 ± 0.07778 (CV 3.3%, n=2) | 2.305 ± 0.06364 (CV 2.8%, n=2) | 0.05 | 1.000 | [-0.05, 0.15] | 是 (噪声内) | 不确定 |
| native_perf_enc_p90_ms_median | 2.785 ± 0.03536 (CV 1.3%, n=2) | 2.775 ± 0.0495 (CV 1.8%, n=2) | 0.01 | 2.000 | [-0.05, 0.07] | 是 (噪声内) | 不确定 |
| native_perf_enc_max_ms_max | 4.215 ± 0.2758 (CV 6.5%, n=2) | 5.600 ± 2.659 (CV 47.5%, n=2) | -1.385 | 5.869 | [-3.460, 0.69] | 是 (噪声内) | 不确定 |
| acq_gap_p50_ms | 8.355 ± 0.007071 (CV 0.1%, n=2) | 8.350 ± 0.01414 (CV 0.2%, n=2) | 0.005 | 1.000 | [-0.01, 0.02] | 是 (噪声内) | 不确定 |
| startup_ms | 1249.2 ± 0.4243 (CV 0.0%, n=2) | 1259.5 ± 0.7778 (CV 0.1%, n=2) | -10.350 | 200.00 | [-10.600, -10.100] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| first_frame_ms | 1249.2 ± 0.4243 (CV 0.0%, n=2) | 1259.5 ± 0.7778 (CV 0.1%, n=2) | -10.350 | 200.00 | [-10.600, -10.100] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| stamp_minus_enc_done_p50_ms | 4.939 ± 0.2425 (CV 4.9%, n=2) | 4.077 ± 0.6866 (CV 16.8%, n=2) | 0.862 | 1.000 | [0.548, 1.176] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| enc_start_to_stamp_p50_ms | 7.304 ± 0.2256 (CV 3.1%, n=2) | 6.428 ± 0.7007 (CV 10.9%, n=2) | 0.877 | 1.000 | [0.541, 1.213] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| gpu_util_mean | 14.810 ± 0.07315 (CV 0.5%, n=2) | 15.328 ± 0.1707 (CV 1.1%, n=2) | -0.5172 | 5.000 | [-0.5862, -0.4483] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| gpu_mem_used_mean_mb | 1791.1 ± 2.999 (CV 0.2%, n=2) | 1802.4 ± 6.827 (CV 0.4%, n=2) | -11.259 | 50.000 | [-13.966, -8.552] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| gpu_power_mean_w | 21.352 ± 0.1478 (CV 0.7%, n=2) | 22.015 ± 0.06047 (CV 0.3%, n=2) | -0.6631 | 5.000 | [-0.7248, -0.6014] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| gpu_temp_max_c | 53.500 ± 0.7071 (CV 1.3%, n=2) | 54.000 ± 0 (CV 0.0%, n=2) | -0.5 | 2.000 | [-1.000, 0] | 是 (噪声内) | 不确定 |
| cpu_total_mean_pct | 14.109 ± 1.350 (CV 9.6%, n=2) | 12.923 ± 4.599 (CV 35.6%, n=2) | 1.186 | 11.899 | [-3.021, 5.393] | 是 (噪声内) | 不确定 |
| rss_total_mean_mb | 94.472 ± 0.1835 (CV 0.2%, n=2) | 94.783 ± 0.1581 (CV 0.2%, n=2) | -0.3108 | 50.000 | [-0.3288, -0.2928] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| dropped | 0 ± 0 (CV —, n=2) | 0 ± 0 (CV —, n=2) | 0 | 1.000 | [0, 0] | 是 (噪声内) | 不确定 |
| clock_resync_count | 0 ± 0 (CV —, n=2) | 0 ± 0 (CV —, n=2) | 0 | 0 | [0, 0] | 是 (噪声内) | 不确定 |

## 4. 各臂指标聚合 / Per-arm aggregates (valid rounds)

| 指标 Metric | old-native mean±SD (n) | rust-native mean±SD (n) |
|---|---|---|
| capture_fps_window_mean | 120.00 ± 0 (n=5) | 120.01 ± 0.02981 (n=5) |
| capture_fps_overall | 120.00 ± 0 (n=5) | 120.01 ± 0.02981 (n=5) |
| capture_mbps_mean | 1.240 ± 0.1838 (n=5) | 1.200 ± 0.1305 (n=5) |
| fresh_ratio | — | 0.9886 ± 0.004621 (n=5) |
| repeats_max | — | 1.400 ± 0.8944 (n=5) |
| au_gap_p50_ms | 8.334 ± 0.01021 (n=5) | 8.317 ± 0.009274 (n=5) |
| au_gap_p90_ms | 9.177 ± 0.06209 (n=5) | 9.142 ± 0.07435 (n=5) |
| enc_ms_p50 | — | 2.376 ± 0.06025 (n=5) |
| enc_ms_p90 | — | 2.812 ± 0.03114 (n=5) |
| enc_ms_p99 | — | 3.506 ± 0.1729 (n=5) |
| enc_ms_max | — | 4.612 ± 1.615 (n=5) |
| native_perf_enc_p50_ms_median | 2.322 ± 0.01095 (n=5) | 2.366 ± 0.09813 (n=5) |
| native_perf_enc_p90_ms_median | 2.808 ± 0.03701 (n=5) | 2.778 ± 0.03114 (n=5) |
| acq_gap_p50_ms | 8.352 ± 0.008367 (n=5) | 8.350 ± 0.01 (n=5) |
| dropped | 0 ± 0 (n=5) | 0 ± 0 (n=5) |
| capture_keyframes | 0 ± 0 (n=5) | 0 ± 0 (n=5) |
| startup_ms | 1276.7 ± 15.490 (n=5) | 1253.4 ± 5.633 (n=5) |
| first_frame_ms | 1280.8 ± 15.453 (n=5) | 1253.4 ± 5.633 (n=5) |
| stop_ms | 45.211 ± 2.316 (n=5) | — |
| wall_ms | 19338.3 ± 14.099 (n=5) | 20350.8 ± 18.558 (n=5) |
| stamp_minus_enc_done_p50_ms | — | 4.521 ± 0.5648 (n=5) |
| enc_start_to_stamp_p50_ms | — | 6.891 ± 0.5751 (n=5) |
| clock_resync_count | 0 ± 0 (n=5) | 0 ± 0 (n=5) |
| gpu_util_mean | 14.814 ± 0.07555 (n=5) | 15.007 ± 0.3078 (n=5) |
| gpu_power_mean_w | 21.524 ± 0.09691 (n=5) | 21.637 ± 0.3562 (n=5) |
| gpu_temp_max_c | 53.400 ± 0.5477 (n=5) | 53.600 ± 0.5477 (n=5) |
| cpu_total_mean_pct | 9.884 ± 2.232 (n=5) | 14.120 ± 2.814 (n=5) |
| rss_total_mean_mb | 86.617 ± 0.175 (n=5) | 94.649 ± 0.2031 (n=5) |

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
