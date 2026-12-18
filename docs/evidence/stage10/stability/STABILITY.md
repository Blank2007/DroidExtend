# Stage 10 no-phone GUI stability (3.0.0, 40 min)

- Started: 2026-12-19T06:55:52+0800
- Finished: 2026-12-19T07:35:56+0800
- Actual duration: 2403.6 s (planned 2400 s)
- Exe: D:\probe_test\stage10\stage\DroidExtend.exe (sha256 c384a02360055bb53185f2006e58be9f91fe3c71fc7a5a59c652c92ca322db77, 4880896 B)
- Data dir: D:\probe_test\stage10-e2e\staging\data-stability
- Scope: no-phone alternative: real DroidExtend GUI window + embedded WebView2; device absent/locked (RUNNING_LOCKED) so real-device mirror/streaming marked BLOCKED separately
- Result: **PASS**

## Summary

~~~json
{
  "samples": 80,
  "duration_s": 2403.6,
  "window_alive_samples": 80,
  "window_alive_rate": 1.0,
  "responsive_samples": 80,
  "responsive_rate": 1.0,
  "unresponsive_count": 0,
  "crash_count": 0,
  "rss_first_mb": 24.17,
  "rss_last_mb": 24.98,
  "rss_peak_mb": 25.05,
  "rss_min_mb": 24.17,
  "rss_delta_mb": 0.81,
  "rss_mean_mb": 24.76,
  "cpu_total_seconds": 18.73,
  "cpu_avg_pct": 0.79,
  "threads_first": 15,
  "threads_last": 10,
  "threads_peak": 15,
  "handles_first": 329,
  "handles_last": 324,
  "handles_peak": 329,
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

- [x] window_appeared — {'pid': 18516, 'hwnd': 2950322, 'launch_to_window_s': 0.15, 'cmdline': 'DroidExtend.exe --data-dir D:\\probe_test\\stage10-e2e\\staging\\data-stability'}
- [x] startup_log_DroidExtend_v3.0.0 — ['22:55:53 [INFO] DroidExtend v3.0.0 启动']
- [x] startup_log_webview_built — ['22:55:54 [INFO] webview built']
- [x] startup_log_tray_icon_ready — ['22:55:54 [INFO] tray icon ready']
- [x] start_screenshot_nonblank — {'file': 't000_start.png', 'bytes': 52357, 'width': 1322, 'height': 988, 'stddev': 23.29, 'mean': 17.0, 'nonblank': True}
- [x] duration_at_least_planned — 2403.6
- [x] samples_at_least_80 — 80
- [x] no_crash — []
- [x] window_alive_rate_full — 1.0
- [x] unresponsive_count_zero — 0
- [x] interactions_all_ok — 7/7
- [x] screenshots_nonblank — 8/8
- [x] quit_exit_code0 — {'wm_close_sent': True, 'dialog_clicked': False, 'forced_kill': False, 'exit_code': 0, 'exit_elapsed_s': 0.2}
- [x] no_leftover_process — []
- [x] no_runtime_err_log_lines — []
- [x] rss_below_512mb — 25.05
- [x] rss_growth_bounded — 0.81

## Interactions

- #1 settings_open_close at 300.0s: ok=True 
- #2 move_window at 600.0s: ok=True 
- #3 minimize_restore at 900.0s: ok=True 
- #4 about_open_close at 1200.0s: ok=True 
- #5 settings_open_close at 1500.0s: ok=True 
- #6 move_window at 1800.0s: ok=True 
- #7 minimize_restore at 2100.0s: ok=True 

## Screenshots

- t000_start.png: 1322x988, stddev=23.29, nonblank=True
- i01_settings_open.png: 1322x988, stddev=20.36, nonblank=True
- i03_restored.png: 1322x988, stddev=23.41, nonblank=True
- i04_about_settings.png: 1322x988, stddev=23.69, nonblank=True
- i04_main_after.png: 1322x988, stddev=23.41, nonblank=True
- i05_settings_open.png: 1322x988, stddev=23.35, nonblank=True
- i07_restored.png: 1322x988, stddev=23.41, nonblank=True
- t_end.png: 1322x988, stddev=23.41, nonblank=True

## BLOCKED real-device items (device RUNNING_LOCKED)

- 3.0.0 real-device mirror smoke: BLOCKED — tablet d1de99c4 in RUNNING_LOCKED (CE locked before first unlock); com.droidextend not direct-boot-aware, am start fails with does not exist. Evidence: lead 06:48 diagnosis; see evidence/smoke/smoke.json.
- 40-minute real-device streaming stability: BLOCKED for same reason; reference stage 7/8 real-device evidence and this 40-min GUI/webview stability as the available 3.0.0 stability evidence.
