# Stage 10 no-phone alternative acceptance — evidence summary (DroidExtend 3.0.0)

- Generated: 2026-12-19T07:40:42+0800
- Exe: dist/dx-app-3.0.0.exe, 4,880,896 B, SHA256 C384A02360055BB53185F2006E58BE9F91FE3C71FC7A5A59C652C92CA322DB77, --version DroidExtend 3.0.0 (stage 7: gui-app-integration); staged copy D:\probe_test\stage10\stage\DroidExtend.exe (same hash).
- Release companions: Setup 28,161,677 B SHA256 E659456FA46AEDCFD649254C9F85F7B88AAE2AEA03E53C4F3B12A14712EA8C5F; APK 162,083 B SHA256 40AE4E42FB5C86485BF5B3EFD3705542FB9A148D32227145E096800F8938FC1D.
- Device: d1de99c4 RUNNING_LOCKED after reboot -> real-device mirror smoke and 40-min real-device streaming BLOCKED; stage 7/8 real-device evidence remains reference.
- Result: GUI smoke PASS 38/38 (2 original Phase-B error-log checks redefined as expected Chinese update modal, raw kept N/A); 40-min GUI stability PASS.

## Smoke (evidence/smoke/)

- Run 06:52:00-06:53:58, recheck 07:36:06-07:37:06.
- A default implicit entry: window 0.15s, logs v3.0.0/webview built/tray ready/window created; main, settings, 使用说明 modal (v3.0.0), 关于 settings (DroidExtend 3.0.0), touch checkbox toggled settings.json true->false->true; exit 0 (0.2s), shutdown logs, no leftover.
- B expected Chinese update modal (vc72 vs bundled vc76), alive/responsive/quit 0; raw error-log checks N/A.
- C --minimized: hidden window + tray, alive, quit 0.
- D explicit gui entry: window + v3.0.0 log, quit 0.
- E no-arg isolated: window 0.19s, settings/log in exe dir, no real-user pointer, v3.0.0 log, quit 0.
- Post-stability recheck: 这次不更新 -> 已停止手机端 App(rc=0), 已启动手机端 App(rc=1), GUI did not crash: 启动编码… / 监听 127.0.0.1:27183，等待手机连接… / 触摸通道监听 / 触摸控制已开启 / 投屏已开始 mirror 1920x1080@60 / gdigrab + libx264; alive/responsive/quit 0/no leftover. See smoke/recheck_notes.md. About-program modal screenshot overwritten by rerun (not archived); source confirms 版本 v3.0.0 (2026-12-19); 04_manual_doc.png shows title v3.0.0.

## 40-min GUI stability (evidence/stability/)

- 2026-12-19T06:55:52+0800 -> 2026-12-19T07:35:56+0800; actual 2403.6 s; samples 80; PASS=True.
- RSS MB first/last/peak/delta: 24.17 / 24.98 / 25.05 / 0.81; CPU avg 0.79% (total 18.73 s); threads first/last/peak 15/10/15; handles first/last/peak 329/324/329.
- Window alive rate 1.0; responsive rate 1.0; unresponsive 0; crash 0; interactions 7/7 (settings_open_close, move_window, minimize_restore, about_open_close, settings_open_close, move_window, minimize_restore); screenshots nonblank 8/8; quit {'wm_close_sent': True, 'dialog_clicked': False, 'forced_kill': False, 'exit_code': 0, 'exit_elapsed_s': 0.2}; leftover 0.
- Files: STABILITY.md, stability.csv, stability-samples.jsonl, stability.json, stability-status.json, run.log, DroidExtend.log, screens/ (8 PNG).

## Evidence inventory

- files: 85; bytes: 4924803; listing in INVENTORY.txt.
