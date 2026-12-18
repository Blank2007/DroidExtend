# Stage 5 A/B 对照 / Stage 5 AB comparison

- created: 2026-12-18T14:09:59+00:00
- A (候选 candidate): rust-session@paired20 — arms: rust-session; rounds: [1, 2, 3, 4, 5]; dirs: tools\tmp\stage5-bench-final\p2\rust-session-r01-paired20, tools\tmp\stage5-bench-final\p2\rust-session-r02-paired20, tools\tmp\stage5-bench-final\p2\rust-session-r03-paired20, tools\tmp\stage5-bench-final\p2\rust-session-r04-paired20, tools\tmp\stage5-bench-final\p2\rust-session-r05-paired20
- B (基线 baseline): old-session@paired20 — arms: old-session; rounds: [1, 2, 3, 4, 5]; dirs: tools\tmp\stage5-bench-final\p2\old-session-r01-paired20, tools\tmp\stage5-bench-final\p2\old-session-r02-paired20, tools\tmp\stage5-bench-final\p2\old-session-r03-paired20, tools\tmp\stage5-bench-final\p2\old-session-r04-paired20, tools\tmp\stage5-bench-final\p2\old-session-r05-paired20
- pairing: index (n_pairs=5, paired=True)
- diff = A − B; MDE = max(2×SD_diff, 预注册门限 floor); 95% CI = percentile bootstrap (n_boot=10000, seed=0); Wilcoxon signed-rank two-sided; HL = Hodges-Lehmann paired estimate; stat=median
- 判定: ★ = CI 排除 0 且 |diff| > MDE (超噪声); 否则在噪声内. 门限来自 stage5_metrics.MDE_FLOORS (审计 §10.5).

| 指标 Metric | A 均值±SD (CV, n) | B 均值±SD (CV, n) | 差值 A−B | 95% CI | MDE | Wilcoxon p | HL 估计 | 噪声内? | 判定 |
|---|---|---|---|---|---|---|---|---|---|
| latency_p50_ms | 14.400 ± 0.8944 (CV 6.2%, n=5) | 14.000 ± 1.000 (CV 7.1%, n=5) | 1.000 | [-2.000, 2.000] | 3.033 | 0.7103 | 0.5 | 是 (噪声内) | 不确定 |
| latency_p90_ms | 18.800 ± 1.643 (CV 8.7%, n=5) | 18.200 ± 2.049 (CV 11.3%, n=5) | 2.000 | [-2.000, 3.000] | 4.817 | 0.5716 | 0.5 | 是 (噪声内) | 不确定 |
| latency_max_ms | 53.400 ± 4.037 (CV 7.6%, n=5) | 52.600 ± 3.912 (CV 7.4%, n=5) | -1.000 | [-4.000, 9.000] | 9.839 | 1 | 0 | 是 (噪声内) | 不确定 |
| net_ms_median | 1.000 ± 0 (CV 0.0%, n=5) | 0.8 ± 0.8367 (CV 104.6%, n=5) | 0 | [-1.000, 1.000] | 1.673 | 0.7728 | 0 | 是 (噪声内) | 不确定 |
| iq_ms_median | 2.000 ± 0 (CV 0.0%, n=5) | 2.000 ± 0 (CV 0.0%, n=5) | 0 | [0, 0] | 1.000 | 1 | 0 | 是 (噪声内) | 不确定 |
| codec_ms_median | 9.800 ± 0.4472 (CV 4.6%, n=5) | 10.000 ± 0 (CV 0.0%, n=5) | 0 | [-1.000, 0] | 2.000 | 1 | 0 | 是 (噪声内) | 不确定 |
| dec_ms_median | 12.800 ± 0.8367 (CV 6.5%, n=5) | 13.200 ± 0.4472 (CV 3.4%, n=5) | -1.000 | [-1.000, 1.000] | 1.789 | 0.4237 | -0.5 | 是 (噪声内) | 不确定 |
| recv_fps_mean | 120.00 ± 0 (CV 0.0%, n=5) | 120.00 ± 0 (CV 0.0%, n=5) | 0 | [0, 0] | 1.000 | 1 | 0 | 是 (噪声内) | 不确定 |
| shown_fps_mean | 119.80 ± 0.4472 (CV 0.4%, n=5) | 120.00 ± 0 (CV 0.0%, n=5) | 0 | [-1.000, 0] | 1.000 | 1 | 0 | 是 (噪声内) | 不确定 |
| capture_fps_overall | 120.00 ± 0 (CV 0.0%, n=5) | 120.00 ± 0 (CV 0.0%, n=5) | 0 | [0, 0] | 0.5 | 1 | 0 | 是 (噪声内) | 不确定 |
| capture_fps_window_mean | 120.00 ± 0 (CV 0.0%, n=5) | 120.00 ± 0 (CV 0.0%, n=5) | 0 | [0, 0] | 0.5 | 1 | 0 | 是 (噪声内) | 不确定 |
| capture_fps_window_min | 119.40 ± 0.8944 (CV 0.7%, n=5) | 119.80 ± 0.4472 (CV 0.4%, n=5) | 0 | [-2.000, 1.000] | 2.280 | 0.5862 | -0.5 | 是 (噪声内) | 不确定 |
| capture_mbps_mean | 1.372 ± 0.29 (CV 21.1%, n=5) | 1.347 ± 0.1665 (CV 12.4%, n=5) | 0.1239 | [-0.3463, 0.3362] | 0.5688 | 1 | 0.005341 | 是 (噪声内) | 不确定 |
| fresh_ratio | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| repeats_max | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| au_gap_p50_ms | 8.319 ± 0.01621 (CV 0.2%, n=5) | 8.322 ± 0.00695 (CV 0.1%, n=5) | 0 | [-0.028, 0.008] | 1.000 | 1 | 0 | 是 (噪声内) | 不确定 |
| au_gap_p90_ms | 9.101 ± 0.03391 (CV 0.4%, n=5) | 9.058 ± 0.01258 (CV 0.1%, n=5) | 0.032 | [0.01, 0.09] | 2.000 | 0.0625 | 0.041 | 是 (噪声内) | CI 排除 0 但 < 门限 |
| enc_ms_p50 | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| enc_ms_p90 | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| enc_ms_p99 | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| enc_ms_max | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| native_perf_enc_p50_ms_median | 2.370 ± 0.05657 (CV 2.4%, n=5) | 2.362 ± 0.06496 (CV 2.8%, n=5) | 0.04 | [-0.08, 0.09] | 1.000 | 1 | 0.005 | 是 (噪声内) | 不确定 |
| native_perf_enc_p90_ms_median | 2.814 ± 0.01517 (CV 0.5%, n=5) | 2.786 ± 0.03647 (CV 1.3%, n=5) | 0.05 | [-0.04, 0.06] | 2.000 | 0.1756 | 0.035 | 是 (噪声内) | 不确定 |
| native_perf_enc_max_ms_max | 3.782 ± 0.3087 (CV 8.2%, n=5) | 3.762 ± 0.2449 (CV 6.5%, n=5) | 0.2 | [-0.4, 0.33] | 3.000 | 1 | -0.015 | 是 (噪声内) | 不确定 |
| acq_gap_p50_ms | 8.344 ± 0.005477 (CV 0.1%, n=5) | 8.358 ± 0.01095 (CV 0.1%, n=5) | -0.02 | [-0.03, 0.01] | 1.000 | 0.1344 | -0.015 | 是 (噪声内) | 不确定 |
| startup_ms | 4769.3 ± 182.73 (CV 3.8%, n=5) | 5384.7 ± 34.830 (CV 0.6%, n=5) | -674.22 | [-788.33, -342.54] | 334.25 | 0.0625 | -635.77 | 否 (超噪声) | 改善 ★ |
| first_frame_ms | 4769.3 ± 182.73 (CV 3.8%, n=5) | 5389.0 ± 34.942 (CV 0.6%, n=5) | -678.83 | [-792.12, -347.25] | 333.71 | 0.0625 | -639.99 | 否 (超噪声) | 改善 ★ |
| stop_ms | 48.000 ± 6.205 (CV 12.9%, n=5) | 63.300 ± 24.849 (CV 39.3%, n=5) | -5.224 | [-56.609, 5.689] | 200.00 | 0.4375 | -10.179 | 是 (噪声内) | 不确定 |
| stamp_minus_enc_done_p50_ms | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| enc_start_to_stamp_p50_ms | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| stamp_to_send_p50_ms | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| send_to_release_est_p50_ms | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| enc_start_to_release_lower_p50_ms | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| enc_start_to_release_lower_p90_ms | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| gpu_util_mean | 15.374 ± 0.4373 (CV 2.8%, n=5) | 15.292 ± 0.3801 (CV 2.5%, n=5) | 0.05128 | [-0.7692, 0.7692] | 5.000 | 1 | 0.05128 | 是 (噪声内) | 不确定 |
| gpu_mem_used_mean_mb | 1748.9 ± 15.712 (CV 0.9%, n=5) | 1745.8 ± 7.314 (CV 0.4%, n=5) | -0.05128 | [-9.769, 25.769] | 50.000 | 1 | -0.05128 | 是 (噪声内) | 不确定 |
| gpu_power_mean_w | 21.970 ± 0.4717 (CV 2.1%, n=5) | 21.839 ± 0.4974 (CV 2.3%, n=5) | 0.1349 | [-0.9123, 0.9462] | 5.000 | 0.8125 | 0.1349 | 是 (噪声内) | 不确定 |
| gpu_temp_max_c | 53.400 ± 0.5477 (CV 1.0%, n=5) | 53.000 ± 0.7071 (CV 1.3%, n=5) | 0 | [0, 1.000] | 2.000 | 0.3458 | 0.5 | 是 (噪声内) | 不确定 |
| cpu_total_mean_pct | 16.544 ± 1.299 (CV 7.9%, n=5) | 12.102 ± 1.244 (CV 10.3%, n=5) | 3.026 | [2.477, 7.292] | 5.000 | 0.0625 | 4.708 | 是 (噪声内) | CI 排除 0 但 < 门限 |
| rss_total_mean_mb | 96.393 ± 0.2361 (CV 0.2%, n=5) | 95.144 ± 0.6779 (CV 0.7%, n=5) | 1.372 | [-0.03596, 2.234] | 50.000 | 0.125 | 1.338 | 是 (噪声内) | 不确定 |
| dropped | 0 ± 0 (CV —, n=5) | 0 ± 0 (CV —, n=5) | 0 | [0, 0] | 1.000 | 1 | 0 | 是 (噪声内) | 不确定 |
| dropped_out | 4.600 ± 2.966 (CV 64.5%, n=5) | 3.600 ± 1.517 (CV 42.1%, n=5) | 2.000 | [-3.000, 6.000] | 7.874 | 0.7835 | 1.500 | 是 (噪声内) | 不确定 |
| skipped | 0 ± 0 (CV —, n=5) | 0 ± 0 (CV —, n=5) | 0 | [0, 0] | 1.000 | 1 | 0 | 是 (噪声内) | 不确定 |
| clock_resync_count | 8.600 ± 2.608 (CV 30.3%, n=5) | 4.800 ± 3.271 (CV 68.1%, n=5) | 5.000 | [-2.000, 8.000] | 7.797 | 0.1362 | 4.000 | 是 (噪声内) | 不确定 |

## 汇总 Summary

- metrics=44; within_noise=30; beyond_noise=2; insufficient=12
- beyond noise: startup_ms, first_frame_ms
- regressions: —
- improvements: startup_ms, first_frame_ms
