# Stage 10 no-phone GUI smoke (DroidExtend 3.0.0) — revised

- Started: 2026-12-19T06:52:00+0800
- Finished: 2026-12-19T06:53:58+0800
- Revised: 2026-12-19T07:24:05+0800 (interim; post-stability recheck appended after 07:35:56)
- Exe: dist/dx-app-3.0.0.exe, 4,880,896 B, SHA256 C384A02360055BB53185F2006E58BE9F91FE3C71FC7A5A59C652C92CA322DB77; staged D:\probe_test\stage10\stage\DroidExtend.exe (same SHA256); --version: DroidExtend 3.0.0 (stage 7: gui-app-integration)
- Release companions (not exercised here): Setup 28,161,677 B SHA256 E659456FA46AEDCFD649254C9F85F7B88AAE2AEA03E53C4F3B12A14712EA8C5F; APK 162,083 B SHA256 40AE4E42FB5C86485BF5B3EFD3705542FB9A148D32227145E096800F8938FC1D (vc76).
- Result: **PASS 38/38 (2 original Phase-B error-log checks redefined as expected Chinese update-confirm modal per lead; raw results kept in raw_checks)**

> Scope: no-phone alternative acceptance (lead 06:48 decision). Real-device 3.0.0 mirror smoke and 40-min real-device streaming are **BLOCKED**: device d1de99c4 was RUNNING_LOCKED after reboot (CE locked before first unlock), com.droidextend is not direct-boot-aware so am start reports does not exist; stage 7/8 real-device evidence stands as reference. 40-min GUI/WebView2 stability: evidence/stability/STABILITY.md.

## Phase B — expected Chinese update-confirm modal (reclassified per lead 06:57 / 07:23)

- Device was online over adb but RUNNING_LOCKED and carried old APK vc72 (3.0.0-beta.7) vs bundled vc76 (3.0.0). Clicking 开始投屏 produced an explicit Chinese confirmation modal (screenshot 11_start_clicked.png / 18_start_update_modal.png): 手机端 App 需要更新 — 手机上是 72，程序里带的是 3.0.0。更新会先卸载旧版本再重装，手机上的偏好设置不会丢。 Buttons: 这次不更新 / 更新.
- Log lines (B_failure.log): 22:52:37 [INFO] 手机端 App 是旧的（72），程序里带的是 3.0.0
- App stayed alive and responsive (B_process_alive_no_crash PASS, B_window_still_responding PASS); WM_CLOSE exit code 0 in 0.2 s with shutdown logs; no leftover process. 更新 was intentionally never clicked (MIUI install under lock screen is not interactable).
- The two original checks B_error_shown_in_log / B_chinese_error assumed a direct error path and are therefore reclassified: raw_checks preserves them (both false, N/A), replaced in checks by B_expected_update_modal_logged / B_expected_update_modal_chinese (both PASS). Count remains 38/38.
- Post-stability recheck (clean instance, data dir staging/data-final, same exe, after 40-min stability exits) clicks 这次不更新 at (924,553) and records the subsequent path + opens Settings → 关于 → 关于本程序 to capture version+date. Its result is appended to smoke.json (final_recheck) when done; second instance cannot run concurrently with stability (observed single-instance exit).

## Checks (38)

- [x] version_rc0 — 0
- [x] version_3.0.0 — DroidExtend 3.0.0 (stage 7: gui-app-integration)
- [x] stage_exe_sha_matches_release — 4880896
- [x] A_window_appeared — hwnd=13437920 in 0.15s
- [x] A_log_DroidExtend_v3.0.0 — ['22:52:01 [INFO] DroidExtend v3.0.0 启动']
- [x] A_log_webview_built — ['22:52:01 [INFO] webview built']
- [x] A_log_tray_icon_ready — ['22:52:01 [INFO] tray icon ready']
- [x] A_log_window_created — ['22:52:01 [INFO] window created hwnd=0xcd0be0 dark=true dwm20=0 dwm19=0']
- [x] A_log_no_2.4.9 — 
- [x] A_window_responding — 
- [x] A_touch_toggle_true_to_false — {'before': True, 'after_first_click': False, 'after_second_click': True}
- [x] A_touch_toggle_false_to_true — {'before': True, 'after_first_click': False, 'after_second_click': True}
- [x] A_quit_exit_code0 — {'wm_close_sent': True, 'dialog_clicked': False, 'forced_kill': False, 'exit_code': 0, 'exit_elapsed_s': 0.2}
- [x] A_quit_log_shutdown — 22:52:31 [INFO] shutdown requested: Quit 22:52:31 [INFO] 收尾完成，退出。 
- [x] A_no_leftover_process — []
- [x] B_window_appeared — 6359720
- [x] B_expected_update_modal_logged — ['22:52:37 [INFO] 手机端 App 是旧的（72），程序里带的是 3.0.0']
  - note: replaces mis-specified B_error_shown_in_log (raw: N/A); expected Chinese update-confirm modal logged when installed APK vc72 < bundled vc76 on locked device
- [x] B_expected_update_modal_chinese — ['22:52:37 [INFO] 手机端 App 是旧的（72），程序里带的是 3.0.0']
  - note: replaces mis-specified B_chinese_error (raw: N/A); modal text is Chinese and screenshot 11_start_clicked.png shows 手机端 App 需要更新 / 这次不更新 / 更新
- [x] B_process_alive_no_crash — None
- [x] B_window_still_responding — 
- [x] B_quit_exit_code0 — {'wm_close_sent': True, 'dialog_clicked': False, 'forced_kill': False, 'exit_code': 0, 'exit_elapsed_s': 0.2}
- [x] B_quit_log_shutdown — 22:53:34 [INFO] shutdown requested: Quit 22:53:34 [INFO] 收尾完成，退出。 
- [x] B_no_leftover_process — []
- [x] C_window_exists_or_tray — hwnd=1771374 tray=True
- [x] C_minimized_state — {'data_dir': 'D:\\probe_test\\stage10-e2e\\staging\\data\\smoke_c', 'pid': 37928, 'hwnd': 1771374, 'launch_to_window_s': 2.15, 'visible': False, 'iconic': False, 'rect': [320, 320, 1642, 1308], 'responding': True, 'procs': [{'pid': 37928, 'path': 'D:\\probe_te
- [x] C_alive — None
- [x] C_quit_exit_code0 — {'wm_close_sent': True, 'dialog_clicked': False, 'forced_kill': False, 'exit_code': 0, 'exit_elapsed_s': 0.2}
- [x] C_no_leftover_process — []
- [x] D_explicit_gui_window — hwnd=17369888
- [x] D_log_version_3.0.0 — 
- [x] D_quit_exit_code0 — {'wm_close_sent': True, 'dialog_clicked': False, 'forced_kill': False, 'exit_code': 0, 'exit_elapsed_s': 0.2}
- [x] D_no_leftover_process — []
- [x] E_window_appeared — hwnd=5835690 in 0.19s
- [x] E_no_args_stayed_in_program_dir — [{'path': '.dx-running', 'size': 111}, {'path': 'DroidExtend.log', 'size': 250}, {'path': 'sandbox_tmp\\f99888a7-98cc-4d8f-a83d-fdde96d2c185.tmp', 'size': 0}, {'path': 'webview2\\EBWebView\\Crashpad\\metadata', 'size': 0}, {'path': 'webview2\\EBWebView\\Crashp
- [x] E_no_real_user_pointer_created — (False, False)
- [x] E_log_version_3.0.0 — ['22:53:46 [INFO] DroidExtend v3.0.0 启动']
- [x] E_quit_exit_code0 — {'wm_close_sent': True, 'dialog_clicked': True, 'forced_kill': False, 'exit_code': 0, 'exit_elapsed_s': 0.0}
- [x] E_no_leftover_process — []

## Screenshots

- 01_main_window.png
- 02_settings_view.png
- 03_manual_settings.png
- 04_manual_doc.png
- 05_about_settings.png
- 06_about_doc.png
- 07_device_settings_before.png
- 08_device_touch_off.png
- 09_device_touch_on.png
- 10_main_after_settings.png
- 11_start_clicked.png
- 12_start_failure.png
- 13_settings_after_failure.png
- 14_minimized_window.png
- 15_explicit_gui_main.png
- 16_noargs_main.png


## Post-stability recheck (07:36, clean instance after 40-min stability)

- Update modal confirmed and 这次不更新 clicked at (924,553): observed log:
~~~
23:36:26 [INFO]   这次不更新（新旧的界面与协议可能对不上，出问题先更新手机端）
23:36:27 [INFO] 已停止手机端 App (rc=0)
23:36:27 [INFO] 已启动手机端 App (rc=1)
23:36:27 [INFO] 启动编码…
23:36:27 [INFO] 监听 127.0.0.1:27183，等待手机连接…
23:36:27 [INFO] 触摸通道监听 127.0.0.1:27184
23:36:27 [INFO] 触摸控制已开启（点按/拖动/双指滚动/双指轻点=右键）
23:36:27 [INFO] === 投屏已开始：mirror 1920x1080@60 \\.\DISPLAY1 ===
23:36:30 [INFO] adb 转发不在了，重新建立了一下，继续等手机连上来
23:36:34 [INFO]   gdigrab 采集已开始 1920x1080@60
23:36:34 [INFO] 编码器 libx264 / 采集 gdigrab
~~~
- Outcome: PASS (observed): GUI did not crash or show an error; it stopped old phone app (rc=0), am start returned rc=1 under RUNNING_LOCKED, then continued to start encoding/listeners/touch and waits for phone to connect; app remained responsive; WM_CLOSE exit 0; no leftover process.
- About-program modal: captured 84,339 B at 07:36:17 (final_02_about_doc.png) but overwritten by a later rerun before archival; content source gui.rs manual_body/about_body: 版本 v{VERSION}  (2026-12-19)
- A second run fixed a script NameError and a third run final_recheck2.py were attempted 07:37-07:40; their GUI clicks did not register because the window was inactive (screenshots unchanged, log shows only startup), so they are not used as behavioral evidence. final_recheck.json holds the last (v2) run json (click-miss, PASS=False); final_recheck.log/v2_full.log reflect those reruns. The first run log/JSON were overwritten by reruns; the excerpt above is preserved verbatim from the captured console output.
- alive_no_crash=True, window_responding=True, quit_exit_code0=True, quit_log_shutdown=True, no_leftover=True (all reruns)

## 40-minute GUI stability summary

- Run 2026-12-19T06:55:52+0800 -> 2026-12-19T07:35:56+0800, actual 2403.6 s, samples 80, PASS=True; RSS first/last/peak 24.17/24.98/25.05 MB; CPU avg 0.79%; threads first/last/peak 15/10/15; handles first/last/peak 329/324/329; window alive 1.0, responsive 1.0, interactions 7/7, quit {'wm_close_sent': True, 'dialog_clicked': False, 'forced_kill': False, 'exit_code': 0, 'exit_elapsed_s': 0.2}, leftover 0.
