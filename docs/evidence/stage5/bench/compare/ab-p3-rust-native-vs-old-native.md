# Stage 5 A/B 对照 / Stage 5 AB comparison

- created: 2026-12-18T14:10:00+00:00
- A (候选 candidate): rust-native@p3on — arms: rust-native; rounds: [1, 2, 3, 4, 5]; dirs: tools\tmp\stage5-bench-final\p3\on\rust-native-r01-p3on, tools\tmp\stage5-bench-final\p3\on\rust-native-r02-p3on, tools\tmp\stage5-bench-final\p3\on\rust-native-r03-p3on, tools\tmp\stage5-bench-final\p3\on\rust-native-r04-p3on, tools\tmp\stage5-bench-final\p3\on\rust-native-r05-p3on
- B (基线 baseline): old-native@p3on — arms: old-native; rounds: [1, 2, 3, 4, 5]; dirs: tools\tmp\stage5-bench-final\p3\on\old-native-r01-p3on, tools\tmp\stage5-bench-final\p3\on\old-native-r02-p3on, tools\tmp\stage5-bench-final\p3\on\old-native-r03-p3on, tools\tmp\stage5-bench-final\p3\on\old-native-r04-p3on, tools\tmp\stage5-bench-final\p3\on\old-native-r05-p3on
- pairing: index (n_pairs=5, paired=True)
- diff = A − B; MDE = max(2×SD_diff, 预注册门限 floor); 95% CI = percentile bootstrap (n_boot=10000, seed=0); Wilcoxon signed-rank two-sided; HL = Hodges-Lehmann paired estimate; stat=median
- 判定: ★ = CI 排除 0 且 |diff| > MDE (超噪声); 否则在噪声内. 门限来自 stage5_metrics.MDE_FLOORS (审计 §10.5).

| 指标 Metric | A 均值±SD (CV, n) | B 均值±SD (CV, n) | 差值 A−B | 95% CI | MDE | Wilcoxon p | HL 估计 | 噪声内? | 判定 |
|---|---|---|---|---|---|---|---|---|---|
| capture_fps_overall | 120.01 ± 0.02981 (CV 0.0%, n=5) | 120.00 ± 0 (CV 0.0%, n=5) | 0 | [0, 0.06667] | 0.5 | 1 | 0 | 是 (噪声内) | 不确定 |
| capture_fps_window_mean | 120.01 ± 0.02981 (CV 0.0%, n=5) | 120.00 ± 0 (CV 0.0%, n=5) | 0 | [0, 0.06667] | 0.5 | 1 | 0 | 是 (噪声内) | 不确定 |
| capture_fps_window_min | 119.80 ± 0.4472 (CV 0.4%, n=5) | 120.00 ± 0 (CV 0.0%, n=5) | 0 | [-1.000, 0] | 0.8944 | 1 | 0 | 是 (噪声内) | 不确定 |
| capture_mbps_mean | 1.200 ± 0.1305 (CV 10.9%, n=5) | 1.240 ± 0.1838 (CV 14.8%, n=5) | 0.0434 | [-0.3477, 0.2101] | 0.4985 | 0.8125 | -0.05178 | 是 (噪声内) | 不确定 |
| fresh_ratio | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| repeats_max | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| au_gap_p50_ms | 8.317 ± 0.009274 (CV 0.1%, n=5) | 8.334 ± 0.01021 (CV 0.1%, n=5) | -0.015 | [-0.04, 0.007] | 1.000 | 0.125 | -0.0165 | 是 (噪声内) | 不确定 |
| au_gap_p90_ms | 9.142 ± 0.07435 (CV 0.8%, n=5) | 9.177 ± 0.06209 (CV 0.7%, n=5) | -0.072 | [-0.168, 0.081] | 2.000 | 0.4375 | -0.0435 | 是 (噪声内) | 不确定 |
| enc_ms_p50 | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| enc_ms_p90 | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| enc_ms_p99 | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| enc_ms_max | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| native_perf_enc_p50_ms_median | 2.366 ± 0.09813 (CV 4.1%, n=5) | 2.322 ± 0.01095 (CV 0.5%, n=5) | 0.04 | [-0.05, 0.18] | 1.000 | 0.4375 | 0.04 | 是 (噪声内) | 不确定 |
| native_perf_enc_p90_ms_median | 2.778 ± 0.03114 (CV 1.1%, n=5) | 2.808 ± 0.03701 (CV 1.3%, n=5) | -0.04 | [-0.09, 0.03] | 2.000 | 0.3125 | -0.03 | 是 (噪声内) | 不确定 |
| native_perf_enc_max_ms_max | 4.664 ± 1.601 (CV 34.3%, n=5) | 3.956 ± 0.1888 (CV 4.8%, n=5) | -0.02 | [-0.11, 3.300] | 3.000 | 0.8125 | 0.185 | 是 (噪声内) | 不确定 |
| acq_gap_p50_ms | 8.350 ± 0.01 (CV 0.1%, n=5) | 8.352 ± 0.008367 (CV 0.1%, n=5) | -0.01 | [-0.02, 0.02] | 1.000 | 0.8902 | 0 | 是 (噪声内) | 不确定 |
| startup_ms | 1253.4 ± 5.633 (CV 0.4%, n=5) | 1276.7 ± 15.490 (CV 1.2%, n=5) | -31.996 | [-46.471, 0.357] | 200.00 | 0.125 | -23.057 | 是 (噪声内) | 不确定 |
| first_frame_ms | 1253.4 ± 5.633 (CV 0.4%, n=5) | 1280.8 ± 15.453 (CV 1.2%, n=5) | -35.955 | [-50.942, -3.437] | 200.00 | 0.0625 | -27.190 | 是 (噪声内) | CI 排除 0 但 < 门限 |
| stop_ms | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| stamp_minus_enc_done_p50_ms | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| enc_start_to_stamp_p50_ms | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| gpu_util_mean | 15.007 ± 0.3078 (CV 2.1%, n=5) | 14.814 ± 0.07555 (CV 0.5%, n=5) | 0.06897 | [-0.1724, 0.6207] | 5.000 | 0.3125 | 0.2241 | 是 (噪声内) | 不确定 |
| gpu_mem_used_mean_mb | 1796.0 ± 6.969 (CV 0.4%, n=5) | 1794.2 ± 4.404 (CV 0.2%, n=5) | 2.552 | [-7.517, 7.310] | 50.000 | 0.625 | 2.552 | 是 (噪声内) | 不确定 |
| gpu_power_mean_w | 21.637 ± 0.3562 (CV 1.6%, n=5) | 21.524 ± 0.09691 (CV 0.5%, n=5) | 0.008621 | [-0.4386, 0.5266] | 5.000 | 0.625 | 0.04397 | 是 (噪声内) | 不确定 |
| gpu_temp_max_c | 53.600 ± 0.5477 (CV 1.0%, n=5) | 53.400 ± 0.5477 (CV 1.0%, n=5) | 0 | [-1.000, 1.000] | 2.000 | 0.7728 | 0 | 是 (噪声内) | 不确定 |
| cpu_total_mean_pct | 14.120 ± 2.814 (CV 19.9%, n=5) | 9.884 ± 2.232 (CV 22.6%, n=5) | 3.252 | [2.005, 7.223] | 5.000 | 0.0625 | 4.352 | 是 (噪声内) | CI 排除 0 但 < 门限 |
| rss_total_mean_mb | 94.649 ± 0.2031 (CV 0.2%, n=5) | 86.617 ± 0.175 (CV 0.2%, n=5) | 8.055 | [7.729, 8.274] | 50.000 | 0.0625 | 8.053 | 是 (噪声内) | CI 排除 0 但 < 门限 |
| dropped | 0 ± 0 (CV —, n=5) | 0 ± 0 (CV —, n=5) | 0 | [0, 0] | 1.000 | 1 | 0 | 是 (噪声内) | 不确定 |
| clock_resync_count | 0 ± 0 (CV —, n=5) | 0 ± 0 (CV —, n=5) | 0 | [0, 0] | 0 | 1 | 0 | 是 (噪声内) | 不确定 |

## 汇总 Summary

- metrics=29; within_noise=20; beyond_noise=0; insufficient=9
- beyond noise: —
- regressions: —
- improvements: —
