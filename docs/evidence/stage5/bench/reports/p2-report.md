# Stage 5 基准汇总报告 / Stage 5 bench summary report

- generated: 2026-12-18T14:09:54+00:00 (tool 1.0.0)
- out dir: tools\tmp\stage5-bench-final\p2
- rounds: 10 (usable 10); arms: old-session, rust-session

## 1. 轮次 / Rounds

| 臂 Arm | 轮 Round | Tag | 状态 Status | 有效 Valid | FPS | fresh_ratio | 关键帧 Keyframes | 样本 Trace events | 目录 Dir |
|---|---|---|---|---|---|---|---|---|---|
| old-session | 1 | paired20 | ok | True | 120.00 | — | 0 | 17 | old-session-r01-paired20 |
| old-session | 2 | paired20 | ok | True | 120.00 | — | 0 | 7 | old-session-r02-paired20 |
| old-session | 3 | paired20 | ok | True | 120.00 | — | 0 | 15 | old-session-r03-paired20 |
| old-session | 4 | paired20 | ok | True | 120.00 | — | 0 | 10 | old-session-r04-paired20 |
| old-session | 5 | paired20 | ok | True | 120.00 | — | 0 | 16 | old-session-r05-paired20 |
| rust-session | 1 | paired20 | ok | True | 120.00 | 0.9908 | 0 | 15 | rust-session-r01-paired20 |
| rust-session | 2 | paired20 | ok | True | 120.00 | 0.9858 | 0 | 18 | rust-session-r02-paired20 |
| rust-session | 3 | paired20 | ok | True | 120.00 | 0.9900 | 0 | 20 | rust-session-r03-paired20 |
| rust-session | 4 | paired20 | ok | True | 120.00 | 0.9933 | 0 | 18 | rust-session-r04-paired20 |
| rust-session | 5 | paired20 | ok | True | 120.00 | 0.9925 | 0 | 19 | rust-session-r05-paired20 |

## 2. A/B 对照（旧版 B vs 新版 A）/ A/B comparisons

### rust-session_vs_old-session

- A(new)=rust-session rounds=[1, 2, 3, 4, 5] dirs=rust-session-r01-paired20, rust-session-r02-paired20, rust-session-r03-paired20, rust-session-r04-paired20, rust-session-r05-paired20
- B(old)=old-session rounds=[1, 2, 3, 4, 5] dirs=old-session-r01-paired20, old-session-r02-paired20, old-session-r03-paired20, old-session-r04-paired20, old-session-r05-paired20
- pairing=index n_pairs=5; diff=A−B; MDE=max(2×SD_diff, floor); 95% CI percentile bootstrap (n_boot=10000); Wilcoxon two-sided; 判定/噪声内列同 compare 表。

| 指标 Metric | 旧版 B (均值±SD) | 新版 A (均值±SD) | 差值 A−B | 门限 MDE | 95% CI | Wilcoxon p | 判定 Decision |
|---|---|---|---|---|---|---|---|
| latency_p50_ms | 14.000 ± 1.000 (CV 7.1%, n=5) | 14.400 ± 0.8944 (CV 6.2%, n=5) | 1.000 | 3.033 | [-2.000, 2.000] | 0.7103 | 不确定 / 是 (噪声内) |
| latency_p90_ms | 18.200 ± 2.049 (CV 11.3%, n=5) | 18.800 ± 1.643 (CV 8.7%, n=5) | 2.000 | 4.817 | [-2.000, 3.000] | 0.5716 | 不确定 / 是 (噪声内) |
| latency_max_ms | 52.600 ± 3.912 (CV 7.4%, n=5) | 53.400 ± 4.037 (CV 7.6%, n=5) | -1.000 | 9.839 | [-4.000, 9.000] | 1 | 不确定 / 是 (噪声内) |
| net_ms_median | 0.8 ± 0.8367 (CV 104.6%, n=5) | 1.000 ± 0 (CV 0.0%, n=5) | 0 | 1.673 | [-1.000, 1.000] | 0.7728 | 不确定 / 是 (噪声内) |
| iq_ms_median | 2.000 ± 0 (CV 0.0%, n=5) | 2.000 ± 0 (CV 0.0%, n=5) | 0 | 1.000 | [0, 0] | 1 | 不确定 / 是 (噪声内) |
| codec_ms_median | 10.000 ± 0 (CV 0.0%, n=5) | 9.800 ± 0.4472 (CV 4.6%, n=5) | 0 | 2.000 | [-1.000, 0] | 1 | 不确定 / 是 (噪声内) |
| dec_ms_median | 13.200 ± 0.4472 (CV 3.4%, n=5) | 12.800 ± 0.8367 (CV 6.5%, n=5) | -1.000 | 1.789 | [-1.000, 1.000] | 0.4237 | 不确定 / 是 (噪声内) |
| recv_fps_mean | 120.00 ± 0 (CV 0.0%, n=5) | 120.00 ± 0 (CV 0.0%, n=5) | 0 | 1.000 | [0, 0] | 1 | 不确定 / 是 (噪声内) |
| shown_fps_mean | 120.00 ± 0 (CV 0.0%, n=5) | 119.80 ± 0.4472 (CV 0.4%, n=5) | 0 | 1.000 | [-1.000, 0] | 1 | 不确定 / 是 (噪声内) |
| capture_fps_overall | 120.00 ± 0 (CV 0.0%, n=5) | 120.00 ± 0 (CV 0.0%, n=5) | 0 | 0.5 | [0, 0] | 1 | 不确定 / 是 (噪声内) |
| capture_fps_window_mean | 120.00 ± 0 (CV 0.0%, n=5) | 120.00 ± 0 (CV 0.0%, n=5) | 0 | 0.5 | [0, 0] | 1 | 不确定 / 是 (噪声内) |
| capture_fps_window_min | 119.80 ± 0.4472 (CV 0.4%, n=5) | 119.40 ± 0.8944 (CV 0.7%, n=5) | 0 | 2.280 | [-2.000, 1.000] | 0.5862 | 不确定 / 是 (噪声内) |
| capture_mbps_mean | 1.347 ± 0.1665 (CV 12.4%, n=5) | 1.372 ± 0.29 (CV 21.1%, n=5) | 0.1239 | 0.5688 | [-0.3463, 0.3362] | 1 | 不确定 / 是 (噪声内) |
| fresh_ratio | — | — | — | — | [—, —] | — | 数据不足 / — |
| repeats_max | — | — | — | — | [—, —] | — | 数据不足 / — |
| au_gap_p50_ms | 8.322 ± 0.00695 (CV 0.1%, n=5) | 8.319 ± 0.01621 (CV 0.2%, n=5) | 0 | 1.000 | [-0.028, 0.008] | 1 | 不确定 / 是 (噪声内) |
| au_gap_p90_ms | 9.058 ± 0.01258 (CV 0.1%, n=5) | 9.101 ± 0.03391 (CV 0.4%, n=5) | 0.032 | 2.000 | [0.01, 0.09] | 0.0625 | CI 排除 0 但 < 门限 / 是 (噪声内) |
| enc_ms_p50 | — | — | — | — | [—, —] | — | 数据不足 / — |
| enc_ms_p90 | — | — | — | — | [—, —] | — | 数据不足 / — |
| enc_ms_p99 | — | — | — | — | [—, —] | — | 数据不足 / — |
| enc_ms_max | — | — | — | — | [—, —] | — | 数据不足 / — |
| native_perf_enc_p50_ms_median | 2.362 ± 0.06496 (CV 2.8%, n=5) | 2.370 ± 0.05657 (CV 2.4%, n=5) | 0.04 | 1.000 | [-0.08, 0.09] | 1 | 不确定 / 是 (噪声内) |
| native_perf_enc_p90_ms_median | 2.786 ± 0.03647 (CV 1.3%, n=5) | 2.814 ± 0.01517 (CV 0.5%, n=5) | 0.05 | 2.000 | [-0.04, 0.06] | 0.1756 | 不确定 / 是 (噪声内) |
| native_perf_enc_max_ms_max | 3.762 ± 0.2449 (CV 6.5%, n=5) | 3.782 ± 0.3087 (CV 8.2%, n=5) | 0.2 | 3.000 | [-0.4, 0.33] | 1 | 不确定 / 是 (噪声内) |
| acq_gap_p50_ms | 8.358 ± 0.01095 (CV 0.1%, n=5) | 8.344 ± 0.005477 (CV 0.1%, n=5) | -0.02 | 1.000 | [-0.03, 0.01] | 0.1344 | 不确定 / 是 (噪声内) |
| startup_ms | 5384.7 ± 34.830 (CV 0.6%, n=5) | 4769.3 ± 182.73 (CV 3.8%, n=5) | -674.22 | 334.25 | [-788.33, -342.54] | 0.0625 | 改善 ★ / 否 (超噪声) |
| first_frame_ms | 5389.0 ± 34.942 (CV 0.6%, n=5) | 4769.3 ± 182.73 (CV 3.8%, n=5) | -678.83 | 333.71 | [-792.12, -347.25] | 0.0625 | 改善 ★ / 否 (超噪声) |
| stop_ms | 63.300 ± 24.849 (CV 39.3%, n=5) | 48.000 ± 6.205 (CV 12.9%, n=5) | -5.224 | 200.00 | [-56.609, 5.689] | 0.4375 | 不确定 / 是 (噪声内) |
| stamp_minus_enc_done_p50_ms | — | — | — | — | [—, —] | — | 数据不足 / — |
| enc_start_to_stamp_p50_ms | — | — | — | — | [—, —] | — | 数据不足 / — |
| stamp_to_send_p50_ms | — | — | — | — | [—, —] | — | 数据不足 / — |
| send_to_release_est_p50_ms | — | — | — | — | [—, —] | — | 数据不足 / — |
| enc_start_to_release_lower_p50_ms | — | — | — | — | [—, —] | — | 数据不足 / — |
| enc_start_to_release_lower_p90_ms | — | — | — | — | [—, —] | — | 数据不足 / — |
| gpu_util_mean | 15.292 ± 0.3801 (CV 2.5%, n=5) | 15.374 ± 0.4373 (CV 2.8%, n=5) | 0.05128 | 5.000 | [-0.7692, 0.7692] | 1 | 不确定 / 是 (噪声内) |
| gpu_mem_used_mean_mb | 1745.8 ± 7.314 (CV 0.4%, n=5) | 1748.9 ± 15.712 (CV 0.9%, n=5) | -0.05128 | 50.000 | [-9.769, 25.769] | 1 | 不确定 / 是 (噪声内) |
| gpu_power_mean_w | 21.839 ± 0.4974 (CV 2.3%, n=5) | 21.970 ± 0.4717 (CV 2.1%, n=5) | 0.1349 | 5.000 | [-0.9123, 0.9462] | 0.8125 | 不确定 / 是 (噪声内) |
| gpu_temp_max_c | 53.000 ± 0.7071 (CV 1.3%, n=5) | 53.400 ± 0.5477 (CV 1.0%, n=5) | 0 | 2.000 | [0, 1.000] | 0.3458 | 不确定 / 是 (噪声内) |
| cpu_total_mean_pct | 12.102 ± 1.244 (CV 10.3%, n=5) | 16.544 ± 1.299 (CV 7.9%, n=5) | 3.026 | 5.000 | [2.477, 7.292] | 0.0625 | CI 排除 0 但 < 门限 / 是 (噪声内) |
| rss_total_mean_mb | 95.144 ± 0.6779 (CV 0.7%, n=5) | 96.393 ± 0.2361 (CV 0.2%, n=5) | 1.372 | 50.000 | [-0.03596, 2.234] | 0.125 | 不确定 / 是 (噪声内) |
| dropped | 0 ± 0 (CV —, n=5) | 0 ± 0 (CV —, n=5) | 0 | 1.000 | [0, 0] | 1 | 不确定 / 是 (噪声内) |
| dropped_out | 3.600 ± 1.517 (CV 42.1%, n=5) | 4.600 ± 2.966 (CV 64.5%, n=5) | 2.000 | 7.874 | [-3.000, 6.000] | 0.7835 | 不确定 / 是 (噪声内) |
| skipped | 0 ± 0 (CV —, n=5) | 0 ± 0 (CV —, n=5) | 0 | 1.000 | [0, 0] | 1 | 不确定 / 是 (噪声内) |
| clock_resync_count | 4.800 ± 3.271 (CV 68.1%, n=5) | 8.600 ± 2.608 (CV 30.3%, n=5) | 5.000 | 7.797 | [-2.000, 8.000] | 0.1362 | 不确定 / 是 (噪声内) |

- summary: within_noise=30, beyond_noise=2, insufficient=12; beyond: startup_ms, first_frame_ms; regressions: —; improvements: startup_ms, first_frame_ms

## 3. A/A 噪声检验 / A/A noise checks

> **Authoritative A/A note (added 2026-12-18, after independent verification M1):** the A/A table embedded in this P2 report was computed from only the first 4 P2 rounds (n=2 per side) and is underpowered (e.g. old-session latency_p90 shows beyond-noise from n=2). The authoritative A/A noise test is the dedicated 12-round run (`reports/aa-report.md`, `compare/aa-rust-session-*.{md,json}`, `compare/aa-old-session-*.{md,json}`; 6 rounds per arm, halves + alternating), where all metrics are within noise. Treat this embedded table as historical/underpowered only.

### old-session — method=halves; A=[1, 2] B=[3, 4]; noise_ok=False; beyond=latency_p90_ms

| 指标 | A 均值±SD | B 均值±SD | 差值 A−B | MDE | 95% CI | 噪声内? | 判定 |
|---|---|---|---|---|---|---|---|
| latency_p50_ms | 13.500 ± 0.7071 (CV 5.2%, n=2) | 14.000 ± 1.414 (CV 10.1%, n=2) | -0.5 | 1.414 | [-1.000, 0] | 是 (噪声内) | 不确定 |
| latency_p90_ms | 16.500 ± 2.121 (CV 12.9%, n=2) | 19.000 ± 1.414 (CV 7.4%, n=2) | -2.500 | 2.000 | [-3.000, -2.000] | 否 (超噪声) | 改善 ★ |
| latency_max_ms | 51.000 ± 4.243 (CV 8.3%, n=2) | 52.000 ± 4.243 (CV 8.2%, n=2) | -1.000 | 3.000 | [-1.000, -1.000] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| net_ms_median | 0.5 ± 0.7071 (CV 141.4%, n=2) | 0.5 ± 0.7071 (CV 141.4%, n=2) | 0 | 1.000 | [0, 0] | 是 (噪声内) | 不确定 |
| iq_ms_median | 2.000 ± 0 (CV 0.0%, n=2) | 2.000 ± 0 (CV 0.0%, n=2) | 0 | 1.000 | [0, 0] | 是 (噪声内) | 不确定 |
| codec_ms_median | 10.000 ± 0 (CV 0.0%, n=2) | 10.000 ± 0 (CV 0.0%, n=2) | 0 | 2.000 | [0, 0] | 是 (噪声内) | 不确定 |
| dec_ms_median | 13.500 ± 0.7071 (CV 5.2%, n=2) | 13.000 ± 0 (CV 0.0%, n=2) | 0.5 | 1.414 | [0, 1.000] | 是 (噪声内) | 不确定 |
| recv_fps_mean | 120.00 ± 0 (CV 0.0%, n=2) | 120.00 ± 0 (CV 0.0%, n=2) | 0 | 1.000 | [0, 0] | 是 (噪声内) | 不确定 |
| shown_fps_mean | 120.00 ± 0 (CV 0.0%, n=2) | 120.00 ± 0 (CV 0.0%, n=2) | 0 | 1.000 | [0, 0] | 是 (噪声内) | 不确定 |
| capture_fps_overall | 120.00 ± 0 (CV 0.0%, n=2) | 120.00 ± 0 (CV 0.0%, n=2) | 0 | 0.5 | [0, 0] | 是 (噪声内) | 不确定 |
| capture_fps_window_mean | 120.00 ± 0 (CV 0.0%, n=2) | 120.00 ± 0 (CV 0.0%, n=2) | 0 | 0.5 | [0, 0] | 是 (噪声内) | 不确定 |
| capture_fps_window_min | 120.00 ± 0 (CV 0.0%, n=2) | 120.00 ± 0 (CV 0.0%, n=2) | 0 | 0.5 | [0, 0] | 是 (噪声内) | 不确定 |
| capture_mbps_mean | 1.349 ± 0.2471 (CV 18.3%, n=2) | 1.350 ± 0.2229 (CV 16.5%, n=2) | -0.0003402 | 0.94 | [-0.3327, 0.332] | 是 (噪声内) | 不确定 |
| au_gap_p50_ms | 8.327 ± 0.009899 (CV 0.1%, n=2) | 8.320 ± 0.00495 (CV 0.1%, n=2) | 0.0075 | 1.000 | [-0.003, 0.018] | 是 (噪声内) | 不确定 |
| au_gap_p90_ms | 9.070 ± 0.01131 (CV 0.1%, n=2) | 9.050 ± 0.002121 (CV 0.0%, n=2) | 0.0195 | 2.000 | [0.013, 0.026] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| native_perf_enc_p50_ms_median | 2.410 ± 0.04243 (CV 1.8%, n=2) | 2.350 ± 0.07071 (CV 3.0%, n=2) | 0.06 | 1.000 | [-0.02, 0.14] | 是 (噪声内) | 不确定 |
| native_perf_enc_p90_ms_median | 2.825 ± 0.007071 (CV 0.3%, n=2) | 2.765 ± 0.007071 (CV 0.3%, n=2) | 0.06 | 2.000 | [0.06, 0.06] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| native_perf_enc_max_ms_max | 3.815 ± 0.1626 (CV 4.3%, n=2) | 3.845 ± 0.3465 (CV 9.0%, n=2) | -0.03 | 3.000 | [-0.16, 0.1] | 是 (噪声内) | 不确定 |
| acq_gap_p50_ms | 8.350 ± 0.01414 (CV 0.2%, n=2) | 8.365 ± 0.007071 (CV 0.1%, n=2) | -0.015 | 1.000 | [-0.03, 0] | 是 (噪声内) | 不确定 |
| startup_ms | 5387.2 ± 12.258 (CV 0.2%, n=2) | 5361.1 ± 42.495 (CV 0.8%, n=2) | 26.175 | 200.00 | [4.794, 47.556] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| first_frame_ms | 5391.4 ± 11.677 (CV 0.2%, n=2) | 5365.3 ± 42.554 (CV 0.8%, n=2) | 26.148 | 200.00 | [4.314, 47.981] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| stop_ms | 71.394 ± 37.074 (CV 51.9%, n=2) | 47.267 ± 14.081 (CV 29.8%, n=2) | 24.127 | 200.00 | [-12.045, 60.298] | 是 (噪声内) | 不确定 |
| gpu_util_mean | 15.154 ± 0.4351 (CV 2.9%, n=2) | 15.205 ± 0.3626 (CV 2.4%, n=2) | -0.05128 | 5.000 | [-0.6154, 0.5128] | 是 (噪声内) | 不确定 |
| gpu_mem_used_mean_mb | 1739.9 ± 2.647 (CV 0.2%, n=2) | 1750.2 ± 9.428 (CV 0.5%, n=2) | -10.308 | 50.000 | [-15.103, -5.513] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| gpu_power_mean_w | 21.662 ± 0.6386 (CV 2.9%, n=2) | 21.818 ± 0.6003 (CV 2.8%, n=2) | -0.1558 | 5.000 | [-1.032, 0.7203] | 是 (噪声内) | 不确定 |
| gpu_temp_max_c | 52.500 ± 0.7071 (CV 1.3%, n=2) | 53.000 ± 0 (CV 0.0%, n=2) | -0.5 | 2.000 | [-1.000, 0] | 是 (噪声内) | 不确定 |
| cpu_total_mean_pct | 11.855 ± 1.049 (CV 8.8%, n=2) | 11.971 ± 2.088 (CV 17.4%, n=2) | -0.1159 | 6.273 | [-2.334, 2.102] | 是 (噪声内) | 不确定 |
| rss_total_mean_mb | 94.882 ± 0.09894 (CV 0.1%, n=2) | 95.432 ± 1.234 (CV 1.3%, n=2) | -0.55 | 50.000 | [-1.492, 0.3923] | 是 (噪声内) | 不确定 |
| dropped | 0 ± 0 (CV —, n=2) | 0 ± 0 (CV —, n=2) | 0 | 1.000 | [0, 0] | 是 (噪声内) | 不确定 |
| dropped_out | 3.500 ± 0.7071 (CV 20.2%, n=2) | 4.000 ± 2.828 (CV 70.7%, n=2) | -0.5 | 7.071 | [-3.000, 2.000] | 是 (噪声内) | 不确定 |
| skipped | 0 ± 0 (CV —, n=2) | 0 ± 0 (CV —, n=2) | 0 | 1.000 | [0, 0] | 是 (噪声内) | 不确定 |
| clock_resync_count | 3.500 ± 4.950 (CV 141.4%, n=2) | 5.500 ± 3.536 (CV 64.3%, n=2) | -2.000 | 2.828 | [-3.000, -1.000] | 是 (噪声内) | CI 排除 0 但 < 门限 |

### rust-session — method=halves; A=[1, 2] B=[3, 4]; noise_ok=False; beyond=capture_fps_window_min, capture_mbps_mean

| 指标 | A 均值±SD | B 均值±SD | 差值 A−B | MDE | 95% CI | 噪声内? | 判定 |
|---|---|---|---|---|---|---|---|
| latency_p50_ms | 14.500 ± 0.7071 (CV 4.9%, n=2) | 15.000 ± 0 (CV 0.0%, n=2) | -0.5 | 1.414 | [-1.000, 0] | 是 (噪声内) | 不确定 |
| latency_p90_ms | 19.000 ± 2.828 (CV 14.9%, n=2) | 19.000 ± 1.414 (CV 7.4%, n=2) | 0 | 8.485 | [-3.000, 3.000] | 是 (噪声内) | 不确定 |
| latency_max_ms | 51.000 ± 5.657 (CV 11.1%, n=2) | 56.000 ± 2.828 (CV 5.1%, n=2) | -5.000 | 16.971 | [-11.000, 1.000] | 是 (噪声内) | 不确定 |
| net_ms_median | 1.000 ± 0 (CV 0.0%, n=2) | 1.000 ± 0 (CV 0.0%, n=2) | 0 | 1.000 | [0, 0] | 是 (噪声内) | 不确定 |
| iq_ms_median | 2.000 ± 0 (CV 0.0%, n=2) | 2.000 ± 0 (CV 0.0%, n=2) | 0 | 1.000 | [0, 0] | 是 (噪声内) | 不确定 |
| codec_ms_median | 9.500 ± 0.7071 (CV 7.4%, n=2) | 10.000 ± 0 (CV 0.0%, n=2) | -0.5 | 2.000 | [-1.000, 0] | 是 (噪声内) | 不确定 |
| dec_ms_median | 12.500 ± 0.7071 (CV 5.7%, n=2) | 13.000 ± 1.414 (CV 10.9%, n=2) | -0.5 | 4.243 | [-2.000, 1.000] | 是 (噪声内) | 不确定 |
| recv_fps_mean | 120.00 ± 0 (CV 0.0%, n=2) | 120.00 ± 0 (CV 0.0%, n=2) | 0 | 1.000 | [0, 0] | 是 (噪声内) | 不确定 |
| shown_fps_mean | 120.00 ± 0 (CV 0.0%, n=2) | 119.50 ± 0.7071 (CV 0.6%, n=2) | 0.5 | 1.414 | [0, 1.000] | 是 (噪声内) | 不确定 |
| capture_fps_overall | 120.00 ± 0 (CV 0.0%, n=2) | 120.00 ± 0 (CV 0.0%, n=2) | 0 | 0.5 | [0, 0] | 是 (噪声内) | 不确定 |
| capture_fps_window_mean | 120.00 ± 0 (CV 0.0%, n=2) | 120.00 ± 0 (CV 0.0%, n=2) | 0 | 0.5 | [0, 0] | 是 (噪声内) | 不确定 |
| capture_fps_window_min | 120.00 ± 0 (CV 0.0%, n=2) | 118.50 ± 0.7071 (CV 0.6%, n=2) | 1.500 | 1.414 | [1.000, 2.000] | 否 (超噪声) | 改善 ★ |
| capture_mbps_mean | 1.080 ± 0.1383 (CV 12.8%, n=2) | 1.619 ± 0.1288 (CV 8.0%, n=2) | -0.5394 | 0.5344 | [-0.7284, -0.3505] | 否 (超噪声) | 退化 ★ |
| fresh_ratio | 0.9883 ± 0.003536 (CV 0.4%, n=2) | 0.9917 ± 0.002357 (CV 0.2%, n=2) | -0.003333 | 0.02 | [-0.0075, 0.0008333] | 是 (噪声内) | 不确定 |
| repeats_max | 1.000 ± 0 (CV 0.0%, n=2) | 1.000 ± 0 (CV 0.0%, n=2) | 0 | 1.000 | [0, 0] | 是 (噪声内) | 不确定 |
| au_gap_p50_ms | 8.313 ± 0.0297 (CV 0.4%, n=2) | 8.325 ± 0.002121 (CV 0.0%, n=2) | -0.0125 | 1.000 | [-0.035, 0.01] | 是 (噪声内) | 不确定 |
| au_gap_p90_ms | 9.127 ± 0.03536 (CV 0.4%, n=2) | 9.084 ± 0.03182 (CV 0.4%, n=2) | 0.0425 | 2.000 | [0.04, 0.045] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| enc_ms_p50 | 2.390 ± 0.02828 (CV 1.2%, n=2) | 2.340 ± 0.01414 (CV 0.6%, n=2) | 0.05 | 1.000 | [0.02, 0.08] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| enc_ms_p90 | 2.795 ± 0.007071 (CV 0.3%, n=2) | 2.785 ± 0.007071 (CV 0.3%, n=2) | 0.01 | 2.000 | [0.01, 0.01] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| enc_ms_p99 | 3.120 ± 0.02828 (CV 0.9%, n=2) | 3.260 ± 0.01414 (CV 0.4%, n=2) | -0.14 | 3.000 | [-0.17, -0.11] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| enc_ms_max | 3.820 ± 0.5657 (CV 14.8%, n=2) | 3.770 ± 0.1131 (CV 3.0%, n=2) | 0.05 | 3.000 | [-0.43, 0.53] | 是 (噪声内) | 不确定 |
| native_perf_enc_p50_ms_median | 2.415 ± 0.07778 (CV 3.2%, n=2) | 2.340 ± 0 (CV 0.0%, n=2) | 0.075 | 1.000 | [0.02, 0.13] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| native_perf_enc_p90_ms_median | 2.810 ± 0.02828 (CV 1.0%, n=2) | 2.820 ± 0 (CV 0.0%, n=2) | -0.01 | 2.000 | [-0.03, 0.01] | 是 (噪声内) | 不确定 |
| native_perf_enc_max_ms_max | 3.840 ± 0.594 (CV 15.5%, n=2) | 3.770 ± 0.1131 (CV 3.0%, n=2) | 0.07 | 3.000 | [-0.43, 0.57] | 是 (噪声内) | 不确定 |
| acq_gap_p50_ms | 8.345 ± 0.007071 (CV 0.1%, n=2) | 8.340 ± 0 (CV 0.0%, n=2) | 0.005 | 1.000 | [0, 0.01] | 是 (噪声内) | 不确定 |
| startup_ms | 4656.0 ± 68.430 (CV 1.5%, n=2) | 4725.3 ± 12.995 (CV 0.3%, n=2) | -69.332 | 200.00 | [-108.53, -30.134] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| first_frame_ms | 4656.0 ± 68.430 (CV 1.5%, n=2) | 4725.3 ± 12.995 (CV 0.3%, n=2) | -69.332 | 200.00 | [-108.53, -30.134] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| stop_ms | 44.500 ± 4.950 (CV 11.1%, n=2) | 47.500 ± 6.364 (CV 13.4%, n=2) | -3.000 | 200.00 | [-4.000, -2.000] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| stamp_minus_enc_done_p50_ms | 4.219 ± 1.442 (CV 34.2%, n=2) | 4.936 ± 0.4158 (CV 8.4%, n=2) | -0.717 | 3.717 | [-2.031, 0.597] | 是 (噪声内) | 不确定 |
| enc_start_to_stamp_p50_ms | 6.623 ± 1.412 (CV 21.3%, n=2) | 7.293 ± 0.4228 (CV 5.8%, n=2) | -0.6695 | 3.670 | [-1.967, 0.628] | 是 (噪声内) | 不确定 |
| stamp_to_send_p50_ms | 0.085 ± 0.007071 (CV 8.3%, n=2) | 0.0905 ± 0.002121 (CV 2.3%, n=2) | -0.0055 | 0.5 | [-0.012, 0.001] | 是 (噪声内) | 不确定 |
| send_to_release_est_p50_ms | 14.415 ± 0.7 (CV 4.9%, n=2) | 14.909 ± 0.002121 (CV 0.0%, n=2) | -0.4945 | 1.396 | [-0.988, -0.001] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| enc_start_to_release_lower_p50_ms | 21.123 ± 2.119 (CV 10.0%, n=2) | 22.293 ± 0.4228 (CV 1.9%, n=2) | -1.169 | 5.084 | [-2.967, 0.628] | 是 (噪声内) | 不确定 |
| enc_start_to_release_lower_p90_ms | 26.220 ± 4.210 (CV 16.1%, n=2) | 26.918 ± 1.813 (CV 6.7%, n=2) | -0.698 | 12.046 | [-4.957, 3.561] | 是 (噪声内) | 不确定 |
| gpu_util_mean | 15.000 ± 0.4351 (CV 2.9%, n=2) | 15.538 ± 0.2538 (CV 1.6%, n=2) | -0.5385 | 5.000 | [-1.026, -0.05128] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| gpu_mem_used_mean_mb | 1733.2 ± 1.668 (CV 0.1%, n=2) | 1763.1 ± 8.830 (CV 0.5%, n=2) | -29.885 | 50.000 | [-34.949, -24.821] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| gpu_power_mean_w | 21.572 ± 0.5238 (CV 2.4%, n=2) | 22.167 ± 0.244 (CV 1.1%, n=2) | -0.5953 | 5.000 | [-1.138, -0.05231] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| gpu_temp_max_c | 53.000 ± 0 (CV 0.0%, n=2) | 53.500 ± 0.7071 (CV 1.3%, n=2) | -0.5 | 2.000 | [-1.000, 0] | 是 (噪声内) | 不确定 |
| cpu_total_mean_pct | 16.564 ± 1.933 (CV 11.7%, n=2) | 17.130 ± 0.9285 (CV 5.4%, n=2) | -0.5668 | 5.723 | [-2.590, 1.457] | 是 (噪声内) | 不确定 |
| rss_total_mean_mb | 96.282 ± 0.1382 (CV 0.1%, n=2) | 96.531 ± 0.3713 (CV 0.4%, n=2) | -0.2492 | 50.000 | [-0.4141, -0.08444] | 是 (噪声内) | CI 排除 0 但 < 门限 |
| dropped | 0 ± 0 (CV —, n=2) | 0 ± 0 (CV —, n=2) | 0 | 1.000 | [0, 0] | 是 (噪声内) | 不确定 |
| dropped_out | 3.000 ± 2.828 (CV 94.3%, n=2) | 4.000 ± 1.414 (CV 35.4%, n=2) | -1.000 | 8.485 | [-4.000, 2.000] | 是 (噪声内) | 不确定 |
| skipped | 0 ± 0 (CV —, n=2) | 0 ± 0 (CV —, n=2) | 0 | 1.000 | [0, 0] | 是 (噪声内) | 不确定 |
| clock_resync_count | 6.500 ± 2.121 (CV 32.6%, n=2) | 9.000 ± 1.414 (CV 15.7%, n=2) | -2.500 | 7.071 | [-5.000, 0] | 是 (噪声内) | 不确定 |

## 4. 各臂指标聚合 / Per-arm aggregates (valid rounds)

| 指标 Metric | old-session mean±SD (n) | rust-session mean±SD (n) |
|---|---|---|
| capture_fps_window_mean | 120.00 ± 0 (n=5) | 120.00 ± 0 (n=5) |
| capture_fps_overall | 120.00 ± 0 (n=5) | 120.00 ± 0 (n=5) |
| capture_mbps_mean | 1.347 ± 0.1665 (n=5) | 1.372 ± 0.29 (n=5) |
| fresh_ratio | — | 0.9905 ± 0.002923 (n=5) |
| repeats_max | — | 1.000 ± 0 (n=5) |
| au_gap_p50_ms | 8.322 ± 0.00695 (n=5) | 8.319 ± 0.01621 (n=5) |
| au_gap_p90_ms | 9.058 ± 0.01258 (n=5) | 9.101 ± 0.03391 (n=5) |
| enc_ms_p50 | — | 2.358 ± 0.03347 (n=5) |
| enc_ms_p90 | — | 2.786 ± 0.0114 (n=5) |
| enc_ms_p99 | — | 3.220 ± 0.09823 (n=5) |
| enc_ms_max | — | 3.774 ± 0.2933 (n=5) |
| native_perf_enc_p50_ms_median | 2.362 ± 0.06496 (n=5) | 2.370 ± 0.05657 (n=5) |
| native_perf_enc_p90_ms_median | 2.786 ± 0.03647 (n=5) | 2.814 ± 0.01517 (n=5) |
| acq_gap_p50_ms | 8.358 ± 0.01095 (n=5) | 8.344 ± 0.005477 (n=5) |
| dropped | 0 ± 0 (n=5) | 0 ± 0 (n=5) |
| capture_keyframes | 0 ± 0 (n=5) | 0 ± 0 (n=5) |
| startup_ms | 5384.7 ± 34.830 (n=5) | 4769.3 ± 182.73 (n=5) |
| first_frame_ms | 5389.0 ± 34.942 (n=5) | 4769.3 ± 182.73 (n=5) |
| stop_ms | 63.300 ± 24.849 (n=5) | 48.000 ± 6.205 (n=5) |
| wall_ms | 30485.7 ± 48.810 (n=5) | 32329.2 ± 29.700 (n=5) |
| stamp_minus_enc_done_p50_ms | — | 4.037 ± 1.467 (n=5) |
| enc_start_to_stamp_p50_ms | — | 6.415 ± 1.459 (n=5) |
| stamp_to_send_p50_ms | — | 0.087 ± 0.004899 (n=5) |
| send_to_release_est_p50_ms | — | 14.313 ± 0.8908 (n=5) |
| enc_start_to_release_lower_p50_ms | — | 20.815 ± 2.345 (n=5) |
| enc_start_to_release_lower_p90_ms | — | 25.827 ± 2.850 (n=5) |
| latency_p50_ms | 14.000 ± 1.000 (n=5) | 14.400 ± 0.8944 (n=5) |
| latency_p90_ms | 18.200 ± 2.049 (n=5) | 18.800 ± 1.643 (n=5) |
| latency_max_ms | 52.600 ± 3.912 (n=5) | 53.400 ± 4.037 (n=5) |
| net_ms_median | 0.8 ± 0.8367 (n=5) | 1.000 ± 0 (n=5) |
| iq_ms_median | 2.000 ± 0 (n=5) | 2.000 ± 0 (n=5) |
| codec_ms_median | 10.000 ± 0 (n=5) | 9.800 ± 0.4472 (n=5) |
| dec_ms_median | 13.200 ± 0.4472 (n=5) | 12.800 ± 0.8367 (n=5) |
| recv_fps_mean | 120.00 ± 0 (n=5) | 120.00 ± 0 (n=5) |
| shown_fps_mean | 120.00 ± 0 (n=5) | 119.80 ± 0.4472 (n=5) |
| dropped_out | 3.600 ± 1.517 (n=5) | 4.600 ± 2.966 (n=5) |
| skipped | 0 ± 0 (n=5) | 0 ± 0 (n=5) |
| clock_resync_count | 4.800 ± 3.271 (n=5) | 8.600 ± 2.608 (n=5) |
| gpu_util_mean | 15.292 ± 0.3801 (n=5) | 15.374 ± 0.4373 (n=5) |
| gpu_power_mean_w | 21.839 ± 0.4974 (n=5) | 21.970 ± 0.4717 (n=5) |
| gpu_temp_max_c | 53.000 ± 0.7071 (n=5) | 53.400 ± 0.5477 (n=5) |
| cpu_total_mean_pct | 12.102 ± 1.244 (n=5) | 16.544 ± 1.299 (n=5) |
| rss_total_mean_mb | 95.144 ± 0.6779 (n=5) | 96.393 ± 0.2361 (n=5) |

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
