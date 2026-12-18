# Stage 5 A/B 对照 / Stage 5 AB comparison

- created: 2026-12-18T14:10:00+00:00
- A (候选 candidate): rust-ddagrab@p3dd — arms: rust-ddagrab; rounds: [1, 2, 3, 4, 5]; dirs: tools\tmp\stage5-bench-final\p3\dd\rust-ddagrab-r01-p3dd, tools\tmp\stage5-bench-final\p3\dd\rust-ddagrab-r02-p3dd, tools\tmp\stage5-bench-final\p3\dd\rust-ddagrab-r03-p3dd, tools\tmp\stage5-bench-final\p3\dd\rust-ddagrab-r04-p3dd, tools\tmp\stage5-bench-final\p3\dd\rust-ddagrab-r05-p3dd
- B (基线 baseline): old-ddagrab@p3dd — arms: old-ddagrab; rounds: [1, 2, 3, 4, 5]; dirs: tools\tmp\stage5-bench-final\p3\dd\old-ddagrab-r01-p3dd, tools\tmp\stage5-bench-final\p3\dd\old-ddagrab-r02-p3dd, tools\tmp\stage5-bench-final\p3\dd\old-ddagrab-r03-p3dd, tools\tmp\stage5-bench-final\p3\dd\old-ddagrab-r04-p3dd, tools\tmp\stage5-bench-final\p3\dd\old-ddagrab-r05-p3dd
- pairing: index (n_pairs=5, paired=True)
- diff = A − B; MDE = max(2×SD_diff, 预注册门限 floor); 95% CI = percentile bootstrap (n_boot=10000, seed=0); Wilcoxon signed-rank two-sided; HL = Hodges-Lehmann paired estimate; stat=median
- 判定: ★ = CI 排除 0 且 |diff| > MDE (超噪声); 否则在噪声内. 门限来自 stage5_metrics.MDE_FLOORS (审计 §10.5).

| 指标 Metric | A 均值±SD (CV, n) | B 均值±SD (CV, n) | 差值 A−B | 95% CI | MDE | Wilcoxon p | HL 估计 | 噪声内? | 判定 |
|---|---|---|---|---|---|---|---|---|---|
| capture_fps_overall | 119.99 ± 0.05578 (CV 0.0%, n=5) | 120.01 ± 0.02981 (CV 0.0%, n=5) | 0 | [-0.1333, 0.06667] | 0.5 | 0.5862 | -0.03333 | 是 (噪声内) | 不确定 |
| capture_fps_window_mean | 119.99 ± 0.05578 (CV 0.0%, n=5) | 120.01 ± 0.02981 (CV 0.0%, n=5) | 0 | [-0.1333, 0.06667] | 0.5 | 0.5862 | -0.03333 | 是 (噪声内) | 不确定 |
| capture_fps_window_min | 118.40 ± 0.8944 (CV 0.8%, n=5) | 118.20 ± 0.4472 (CV 0.4%, n=5) | 1.000 | [-2.000, 1.000] | 2.608 | 0.8501 | 0.5 | 是 (噪声内) | 不确定 |
| capture_mbps_mean | 4.272 ± 1.106 (CV 25.9%, n=5) | 3.964 ± 0.8652 (CV 21.8%, n=5) | 0.0341 | [-1.688, 3.070] | 3.447 | 0.8125 | 0.06126 | 是 (噪声内) | 不确定 |
| au_gap_p50_ms | 4.772 ± 1.429 (CV 29.9%, n=5) | 3.854 ± 0.1068 (CV 2.8%, n=5) | 0.222 | [-0.117, 3.206] | 2.823 | 0.3125 | 0.6405 | 是 (噪声内) | 不确定 |
| au_gap_p90_ms | 15.506 ± 0.2562 (CV 1.7%, n=5) | 15.619 ± 0.3707 (CV 2.4%, n=5) | -0.009 | [-0.512, 0.356] | 2.000 | 0.625 | -0.078 | 是 (噪声内) | 不确定 |
| startup_ms | 1203.1 ± 0.5459 (CV 0.0%, n=5) | 2627.8 ± 183.51 (CV 7.0%, n=5) | -1428.0 | [-1660.5, -1232.4] | 367.03 | 0.0625 | -1428.0 | 否 (超噪声) | 改善 ★ |
| first_frame_ms | 1203.1 ± 0.5459 (CV 0.0%, n=5) | 2628.2 ± 183.45 (CV 7.0%, n=5) | -1428.5 | [-1661.0, -1233.0] | 366.91 | 0.0625 | -1428.5 | 否 (超噪声) | 改善 ★ |
| stop_ms | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| gpu_util_mean | 14.869 ± 0.2619 (CV 1.8%, n=5) | 14.878 ± 0.2481 (CV 1.7%, n=5) | -0.1034 | [-0.1851, 0.3448] | 5.000 | 0.8125 | -0.05057 | 是 (噪声内) | 不确定 |
| gpu_mem_used_mean_mb | 1884.2 ± 13.385 (CV 0.7%, n=5) | 1880.2 ± 5.959 (CV 0.3%, n=5) | 1.000 | [-16.414, 33.897] | 50.000 | 0.8125 | 1.000 | 是 (噪声内) | 不确定 |
| gpu_power_mean_w | 22.064 ± 0.403 (CV 1.8%, n=5) | 22.175 ± 0.2979 (CV 1.3%, n=5) | -0.2021 | [-0.5333, 0.4607] | 5.000 | 0.4375 | -0.1393 | 是 (噪声内) | 不确定 |
| gpu_temp_max_c | 54.400 ± 0.5477 (CV 1.0%, n=5) | 54.200 ± 0.4472 (CV 0.8%, n=5) | 0 | [0, 1.000] | 2.000 | 1 | 0 | 是 (噪声内) | 不确定 |
| cpu_total_mean_pct | 13.117 ± 2.584 (CV 19.7%, n=5) | 11.514 ± 2.381 (CV 20.7%, n=5) | 1.938 | [-1.413, 5.237] | 5.349 | 0.3125 | 1.912 | 是 (噪声内) | 不确定 |
| rss_total_mean_mb | 159.83 ± 0.3028 (CV 0.2%, n=5) | 152.55 ± 0.1526 (CV 0.1%, n=5) | 7.182 | [6.880, 7.965] | 50.000 | 0.0625 | 7.182 | 是 (噪声内) | CI 排除 0 但 < 门限 |
| clock_resync_count | 0 ± 0 (CV —, n=5) | 0 ± 0 (CV —, n=5) | 0 | [0, 0] | 0 | 1 | 0 | 是 (噪声内) | 不确定 |

## 汇总 Summary

- metrics=16; within_noise=13; beyond_noise=2; insufficient=1
- beyond noise: startup_ms, first_frame_ms
- regressions: —
- improvements: startup_ms, first_frame_ms
