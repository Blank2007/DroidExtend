# Stage 11 no-phone GUI stability (3.0.1, 40 min)

- Started: 2026-12-19T16:44:40+0800
- Finished: 2026-12-19T17:24:44+0800
- Actual duration: 2403.8 s (planned 2400 s)
- Exe: D:\probe_test\stage11-e2e\stage\DroidExtend.exe (sha256 ec40d3884c479dd7f3dc08ddf73a2e4bcfa3c3aae911f99e03dbd6cd4f72e19d, 4889600 B)
- Data dir: D:\probe_test\stage11-e2e\staging\data-stability
- Scope: no-phone 40-minute GUI/WebView2 stability for the 3.0.1 final exe; real-device multi-round regression is recorded separately under evidence/real-full
- Result: **PASS**

## Summary

~~~json
{
  "samples": 80,
  "duration_s": 2403.8,
  "window_alive_samples": 80,
  "window_alive_rate": 1.0,
  "responsive_samples": 80,
  "responsive_rate": 1.0,
  "unresponsive_count": 0,
  "crash_count": 0,
  "rss_first_mb": 26.44,
  "rss_last_mb": 27.19,
  "rss_peak_mb": 27.38,
  "rss_min_mb": 26.44,
  "rss_delta_mb": 0.75,
  "rss_mean_mb": 26.97,
  "cpu_total_seconds": 20.42,
  "cpu_avg_pct": 0.86,
  "threads_first": 15,
  "threads_last": 10,
  "threads_peak": 15,
  "handles_first": 354,
  "handles_last": 349,
  "handles_peak": 355,
  "interactions_total": 7,
  "interactions_ok": 7,
  "screenshots_total": 8,
  "screenshots_nonblank": 8,
  "quit": {
    "wm_close_sent": true,
    "dialog_clicked": false,
    "forced_kill": false,
    "exit_code": 0,
    "exit_elapsed_s": 0.2
  },
  "leftover_processes": 0
}
~~~

## Checks

- [x] window_appeared — {'pid': 17932, 'hwnd': 17500968, 'launch_to_window_s': 0.31, 'cmdline': 'DroidExtend.exe --data-dir D:\\probe_test\\stage11-e2e\\staging\\data-stability'}
- [x] startup_log_DroidExtend_v3.0.1 — ['08:44:41 [INFO] DroidExtend v3.0.1 启动']
- [x] startup_log_webview_built — ['08:44:42 [INFO] webview built']
- [x] startup_log_tray_icon_ready — ['08:44:42 [INFO] tray icon ready']
- [x] start_screenshot_nonblank — {'file': 't000_start.png', 'bytes': 52903, 'width': 1322, 'height': 988, 'stddev': 23.52, 'mean': 17.09, 'nonblank': True}
- [x] duration_at_least_planned — 2403.8
- [x] samples_at_least_80 — 80
- [x] no_crash — []
- [x] window_alive_rate_full — 1.0
- [x] unresponsive_count_zero — 0
- [x] interactions_all_ok — 7/7
- [x] screenshots_nonblank — 8/8
- [x] quit_exit_code0 — {'wm_close_sent': True, 'dialog_clicked': False, 'forced_kill': False, 'exit_code': 0, 'exit_elapsed_s': 0.2}
- [x] no_leftover_process — []
- [x] no_runtime_err_log_lines — []
- [x] rss_below_512mb — 27.38
- [x] rss_growth_bounded — 0.75

## Interactions

- #1 settings_open_close at 300.0s: ok=True 
- #2 move_window at 600.0s: ok=True 
- #3 minimize_restore at 900.0s: ok=True 
- #4 about_open_close at 1200.0s: ok=True 
- #5 settings_open_close at 1500.0s: ok=True 
- #6 move_window at 1800.0s: ok=True 
- #7 minimize_restore at 2100.0s: ok=True 

## Screenshots

- t000_start.png: 1322x988, stddev=23.52, nonblank=True
- i01_settings_open.png: 1322x988, stddev=20.35, nonblank=True
- i03_restored.png: 1322x988, stddev=23.63, nonblank=True
- i04_about_settings.png: 1322x988, stddev=23.68, nonblank=True
- i04_main_after.png: 1322x988, stddev=23.63, nonblank=True
- i05_settings_open.png: 1322x988, stddev=23.35, nonblank=True
- i07_restored.png: 1322x988, stddev=23.63, nonblank=True
- t_end.png: 1322x988, stddev=23.52, nonblank=True

## Related real-device evidence

- Full multi-round real-device regression (mirror 60/30/120 fps, gestures, touch toggle, auto-cast, UI pages, MINOR-1 autostart): see evidence/real-full/ and the acceptance report.
- This 40-minute run covers the final 3.0.1 GUI/WebView2 process with no phone attached (idle, settings/about pages, move/minimize/restore, graceful quit).
