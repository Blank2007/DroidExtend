# Stage 5 A/B 对照 / Stage 5 AB comparison

- created: 2026-12-18T14:10:00+00:00
- A (候选 candidate): rust-gdigrab@p3gd — arms: rust-gdigrab; rounds: [1, 2, 3]; dirs: tools\tmp\stage5-bench-final\p3\gd\rust-gdigrab-r01-p3gd, tools\tmp\stage5-bench-final\p3\gd\rust-gdigrab-r02-p3gd, tools\tmp\stage5-bench-final\p3\gd\rust-gdigrab-r03-p3gd
- B (基线 baseline): old-gdigrab@p3gd — arms: old-gdigrab; rounds: [1, 2, 3]; dirs: tools\tmp\stage5-bench-final\p3\gd\old-gdigrab-r01-p3gd, tools\tmp\stage5-bench-final\p3\gd\old-gdigrab-r02-p3gd, tools\tmp\stage5-bench-final\p3\gd\old-gdigrab-r03-p3gd
- pairing: index (n_pairs=3, paired=True)
- diff = A − B; MDE = max(2×SD_diff, 预注册门限 floor); 95% CI = percentile bootstrap (n_boot=10000, seed=0); Wilcoxon signed-rank two-sided; HL = Hodges-Lehmann paired estimate; stat=median
- 判定: ★ = CI 排除 0 且 |diff| > MDE (超噪声); 否则在噪声内. 门限来自 stage5_metrics.MDE_FLOORS (审计 §10.5).

| 指标 Metric | A 均值±SD (CV, n) | B 均值±SD (CV, n) | 差值 A−B | 95% CI | MDE | Wilcoxon p | HL 估计 | 噪声内? | 判定 |
|---|---|---|---|---|---|---|---|---|---|
| capture_fps_overall | 121.04 ± 0.9365 (CV 0.8%, n=3) | 119.84 ± 0.6475 (CV 0.5%, n=3) | 0.7333 | [0.06667, 2.800] | 2.850 | 0.25 | 1.083 | 是 (噪声内) | CI 排除 0 但 < 门限 |
| capture_fps_window_mean | 121.04 ± 0.9365 (CV 0.8%, n=3) | 119.84 ± 0.6475 (CV 0.5%, n=3) | 0.7333 | [0.06667, 2.800] | 2.850 | 0.25 | 1.083 | 是 (噪声内) | CI 排除 0 但 < 门限 |
| capture_fps_window_min | 117.00 ± 1.732 (CV 1.5%, n=3) | 113.33 ± 2.082 (CV 1.8%, n=3) | 4.000 | [2.000, 5.000] | 3.055 | 0.25 | 3.750 | 否 (超噪声) | 改善 ★ |
| capture_mbps_mean | 3.695 ± 0.2782 (CV 7.5%, n=3) | 3.626 ± 0.106 (CV 2.9%, n=3) | -0.00331 | [-0.08868, 0.2981] | 0.4063 | 1 | 0.05069 | 是 (噪声内) | 不确定 |
| au_gap_p50_ms | 7.054 ± 0.251 (CV 3.6%, n=3) | 7.041 ± 0.3095 (CV 4.4%, n=3) | 0.027 | [-0.084, 0.096] | 1.000 | 0.75 | 0.0165 | 是 (噪声内) | 不确定 |
| au_gap_p90_ms | 12.772 ± 1.014 (CV 7.9%, n=3) | 13.392 ± 0.6363 (CV 4.8%, n=3) | -0.664 | [-0.984, -0.211] | 2.000 | 0.25 | -0.6307 | 是 (噪声内) | CI 排除 0 但 < 门限 |
| startup_ms | 1203.1 ± 0.2082 (CV 0.0%, n=3) | 1211.2 ± 0.2483 (CV 0.0%, n=3) | -8.387 | [-8.411, -7.624] | 200.00 | 0.25 | -8.202 | 是 (噪声内) | CI 排除 0 但 < 门限 |
| first_frame_ms | 1203.1 ± 0.2082 (CV 0.0%, n=3) | 1211.8 ± 0.09321 (CV 0.0%, n=3) | -8.681 | [-8.959, -8.422] | 200.00 | 0.25 | -8.686 | 是 (噪声内) | CI 排除 0 但 < 门限 |
| stop_ms | — | — | — | [—, —] | — | — | — | — | 数据不足 |
| gpu_util_mean | 17.713 ± 0.3845 (CV 2.2%, n=3) | 17.690 ± 0.3633 (CV 2.1%, n=3) | -0.06897 | [-0.06897, 0.2069] | 5.000 | 1 | -8.882e-16 | 是 (噪声内) | 不确定 |
| gpu_mem_used_mean_mb | 1914.5 ± 13.120 (CV 0.7%, n=3) | 1919.3 ± 10.505 (CV 0.5%, n=3) | -0.2069 | [-19.310, 5.138] | 50.000 | 0.75 | -3.647 | 是 (噪声内) | 不确定 |
| gpu_power_mean_w | 21.393 ± 0.08144 (CV 0.4%, n=3) | 21.206 ± 0.1562 (CV 0.7%, n=3) | 0.1848 | [0.05241, 0.3241] | 5.000 | 0.25 | 0.1866 | 是 (噪声内) | CI 排除 0 但 < 门限 |
| gpu_temp_max_c | 54.333 ± 0.5774 (CV 1.1%, n=3) | 54.333 ± 0.5774 (CV 1.1%, n=3) | 0 | [0, 0] | 2.000 | 1 | 0 | 是 (噪声内) | 不确定 |
| cpu_total_mean_pct | 367.69 ± 45.056 (CV 12.3%, n=3) | 358.90 ± 14.589 (CV 4.1%, n=3) | -3.145 | [-34.950, 64.467] | 101.54 | 1 | 5.807 | 是 (噪声内) | 不确定 |
| rss_total_mean_mb | 339.38 ± 5.868 (CV 1.7%, n=3) | 330.34 ± 6.492 (CV 2.0%, n=3) | 7.317 | [6.606, 13.215] | 50.000 | 0.25 | 8.614 | 是 (噪声内) | CI 排除 0 但 < 门限 |
| clock_resync_count | 0 ± 0 (CV —, n=3) | 0 ± 0 (CV —, n=3) | 0 | [0, 0] | 0 | 1 | 0 | 是 (噪声内) | 不确定 |

## 汇总 Summary

- metrics=16; within_noise=14; beyond_noise=1; insufficient=1
- beyond noise: capture_fps_window_min
- regressions: —
- improvements: capture_fps_window_min
