# Stage 5 A/B 对照 / Stage 5 AB comparison

- created: 2026-12-18T14:09:59+00:00
- A (候选 candidate): rust-native@p3nd — arms: rust-native; rounds: [1, 2, 3, 4, 5]; dirs: tools\tmp\stage5-bench-final\p3\nd\rust-native-r01-p3nd, tools\tmp\stage5-bench-final\p3\nd\rust-native-r02-p3nd, tools\tmp\stage5-bench-final\p3\nd\rust-native-r03-p3nd, tools\tmp\stage5-bench-final\p3\nd\rust-native-r04-p3nd, tools\tmp\stage5-bench-final\p3\nd\rust-native-r05-p3nd
- B (基线 baseline): native-direct@p3nd — arms: native-direct; rounds: [1, 2, 3, 4, 5]; dirs: tools\tmp\stage5-bench-final\p3\nd\native-direct-r01-p3nd, tools\tmp\stage5-bench-final\p3\nd\native-direct-r02-p3nd, tools\tmp\stage5-bench-final\p3\nd\native-direct-r03-p3nd, tools\tmp\stage5-bench-final\p3\nd\native-direct-r04-p3nd, tools\tmp\stage5-bench-final\p3\nd\native-direct-r05-p3nd
- pairing: index (n_pairs=5, paired=True)
- diff = A − B; MDE = max(2×SD_diff, 预注册门限 floor); 95% CI = percentile bootstrap (n_boot=10000, seed=0); Wilcoxon signed-rank two-sided; HL = Hodges-Lehmann paired estimate; stat=median
- 判定: ★ = CI 排除 0 且 |diff| > MDE (超噪声); 否则在噪声内. 门限来自 stage5_metrics.MDE_FLOORS (审计 §10.5).

| 指标 Metric | A 均值±SD (CV, n) | B 均值±SD (CV, n) | 差值 A−B | 95% CI | MDE | Wilcoxon p | HL 估计 | 噪声内? | 判定 |
|---|---|---|---|---|---|---|---|---|---|
| capture_fps_overall | 120.01 ± 0.02981 (CV 0.0%, n=5) | 120.00 ± 0 (CV 0.0%, n=5) | 0 | [0, 0.06667] | 0.5 | 1 | 0 | 是 (噪声内) | 不确定 |
| capture_fps_window_mean | 120.01 ± 0.02981 (CV 0.0%, n=5) | 120.00 ± 0 (CV 0.0%, n=5) | 0 | [0, 0.06667] | 0.5 | 1 | 0 | 是 (噪声内) | 不确定 |
| capture_fps_window_min | 119.80 ± 0.4472 (CV 0.4%, n=5) | 120.00 ± 0 (CV 0.0%, n=5) | 0 | [-1.000, 0] | 0.8944 | 1 | 0 | 是 (噪声内) | 不确定 |
| capture_mbps_mean | 1.860 ± 0.6844 (CV 36.8%, n=5) | 1.762 ± 0.5641 (CV 32.0%, n=5) | -0.09281 | [-0.3822, 1.201] | 1.290 | 0.8125 | -0.09281 | 是 (噪声内) | 不确定 |
| fresh_ratio | 0.9888 ± 0.006585 (CV 0.7%, n=5) | 0.9868 ± 0.005067 (CV 0.5%, n=5) | 0.003889 | [-0.01443, 0.008333] | 0.02 | 0.5879 | 0.003889 | 是 (噪声内) | 不确定 |
| repeats_max | 1.600 ± 1.342 (CV 83.9%, n=5) | 1.200 ± 0.4472 (CV 37.3%, n=5) | 0 | [0, 2.000] | 1.789 | 1 | 0 | 是 (噪声内) | 不确定 |
| au_gap_p50_ms | 8.332 ± 0.004393 (CV 0.1%, n=5) | 8.334 ± 0.01177 (CV 0.1%, n=5) | 0 | [-0.023, 0.01] | 1.000 | 1 | 0 | 是 (噪声内) | 不确定 |
| au_gap_p90_ms | 9.091 ± 0.1248 (CV 1.4%, n=5) | 9.120 ± 0.07697 (CV 0.8%, n=5) | -0.033 | [-0.217, 0.236] | 2.000 | 0.8125 | -0.033 | 是 (噪声内) | 不确定 |
| enc_ms_p50 | 2.268 ± 0.03271 (CV 1.4%, n=5) | 2.254 ± 0.02608 (CV 1.2%, n=5) | 0 | [-0.01, 0.05] | 1.000 | 0.5 | 0.015 | 是 (噪声内) | 不确定 |
| enc_ms_p90 | 2.742 ± 0.1236 (CV 4.5%, n=5) | 2.762 ± 0.03633 (CV 1.3%, n=5) | -0.03 | [-0.17, 0.19] | 2.000 | 0.625 | -0.03 | 是 (噪声内) | 不确定 |
| enc_ms_p99 | 3.506 ± 0.3706 (CV 10.6%, n=5) | 3.546 ± 0.1426 (CV 4.0%, n=5) | 0.09 | [-0.5, 0.32] | 3.000 | 1 | -0.055 | 是 (噪声内) | 不确定 |
| enc_ms_max | 4.020 ± 0.3865 (CV 9.6%, n=5) | 4.328 ± 0.1698 (CV 3.9%, n=5) | -0.12 | [-1.280, 0.11] | 3.000 | 0.1875 | -0.125 | 是 (噪声内) | 不确定 |
| native_perf_enc_p50_ms_median | 2.256 ± 0.0305 (CV 1.4%, n=5) | 2.246 ± 0.0251 (CV 1.1%, n=5) | 0.01 | [-0.04, 0.06] | 1.000 | 0.625 | 0.01 | 是 (噪声内) | 不确定 |
| native_perf_enc_p90_ms_median | 2.744 ± 0.1033 (CV 3.8%, n=5) | 2.732 ± 0.04207 (CV 1.5%, n=5) | 0.03 | [-0.18, 0.18] | 2.000 | 1 | 0.015 | 是 (噪声内) | 不确定 |
| native_perf_enc_max_ms_max | 4.030 ± 0.3789 (CV 9.4%, n=5) | 4.278 ± 0.2204 (CV 5.2%, n=5) | -0.12 | [-1.260, 0.16] | 3.000 | 0.625 | -0.12 | 是 (噪声内) | 不确定 |
| acq_gap_p50_ms | 8.360 ± 0.01581 (CV 0.2%, n=5) | 8.358 ± 0.004472 (CV 0.1%, n=5) | 0.01 | [-0.02, 0.02] | 1.000 | 0.7835 | 8.882e-16 | 是 (噪声内) | 不确定 |
| startup_ms | 1259.1 ± 6.523 (CV 0.5%, n=5) | 272.07 ± 15.161 (CV 5.6%, n=5) | 985.56 | [976.35, 999.28] | 200.00 | 0.0625 | 986.99 | 否 (超噪声) | 退化 ★ |
| first_frame_ms | 1259.1 ± 6.523 (CV 0.5%, n=5) | 272.07 ± 15.161 (CV 5.6%, n=5) | 985.56 | [976.35, 999.28] | 200.00 | 0.0625 | 986.99 | 否 (超噪声) | 退化 ★ |
| stop_ms | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| stamp_minus_enc_done_p50_ms | 4.003 ± 1.297 (CV 32.4%, n=5) | 2.298 ± 0.3039 (CV 13.2%, n=5) | 2.103 | [0.398, 3.026] | 2.301 | 0.0625 | 1.712 | 是 (噪声内) | CI 排除 0 但 < 门限 |
| enc_start_to_stamp_p50_ms | 6.323 ± 1.292 (CV 20.4%, n=5) | 4.630 ± 0.2714 (CV 5.9%, n=5) | 2.104 | [0.335, 3.045] | 2.365 | 0.0625 | 1.690 | 是 (噪声内) | CI 排除 0 但 < 门限 |
| gpu_util_mean | 16.193 ± 1.767 (CV 10.9%, n=5) | 16.131 ± 1.279 (CV 7.9%, n=5) | -0.1724 | [-0.2069, 0.931] | 5.000 | 0.5879 | -0.1207 | 是 (噪声内) | 不确定 |
| gpu_mem_used_mean_mb | 1814.4 ± 55.504 (CV 3.1%, n=5) | 1808.7 ± 41.174 (CV 2.3%, n=5) | 1.138 | [-27.828, 34.793] | 50.000 | 0.8125 | 3.483 | 是 (噪声内) | 不确定 |
| gpu_power_mean_w | 23.277 ± 1.888 (CV 8.1%, n=5) | 23.002 ± 1.241 (CV 5.4%, n=5) | -0.0369 | [-0.2197, 1.489] | 5.000 | 0.8125 | 0.07259 | 是 (噪声内) | 不确定 |
| gpu_temp_max_c | 55.000 ± 0.7071 (CV 1.3%, n=5) | 54.400 ± 0.8944 (CV 1.6%, n=5) | 1.000 | [0, 1.000] | 2.000 | 0.1489 | 0.5 | 是 (噪声内) | 不确定 |
| cpu_total_mean_pct | 14.130 ± 2.027 (CV 14.3%, n=5) | 11.476 ± 2.765 (CV 24.1%, n=5) | 1.782 | [-0.09495, 7.602] | 6.336 | 0.125 | 1.991 | 是 (噪声内) | 不确定 |
| rss_total_mean_mb | 95.874 ± 2.156 (CV 2.2%, n=5) | 88.392 ± 1.932 (CV 2.2%, n=5) | 7.340 | [3.056, 12.260] | 50.000 | 0.0625 | 7.376 | 是 (噪声内) | CI 排除 0 但 < 门限 |
| dropped | 0 ± 0 (CV —, n=5) | 0 ± 0 (CV —, n=5) | 0 | [0, 0] | 1.000 | 1 | 0 | 是 (噪声内) | 不确定 |
| clock_resync_count | 0 ± 0 (CV —, n=5) | 0 ± 0 (CV —, n=5) | 0 | [0, 0] | 0 | 1 | 0 | 是 (噪声内) | 不确定 |

## 汇总 Summary

- metrics=29; within_noise=26; beyond_noise=2; insufficient=1
- beyond noise: startup_ms, first_frame_ms
- regressions: startup_ms, first_frame_ms
- improvements: —
