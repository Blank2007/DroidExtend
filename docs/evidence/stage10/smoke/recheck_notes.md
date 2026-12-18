# Post-stability recheck notes

- final_recheck.py first run 07:36:06-07:37:06 (data dir staging/data-final)
- captured 84,339 B at 07:36:17 (final_02_about_doc.png) but overwritten by a later rerun before archival; content source gui.rs manual_body/about_body: 版本 v{VERSION}  (2026-12-19)
- confirmed: log lines 23:36:22 手机上的 App 是旧的：手机 3.0.0-beta.7（versionCode 72），这里是 3.0.0（76） / 手机端 App 是旧的（72），程序里带的是 3.0.0; screenshot 11_start_clicked.png (original smoke run) shows modal 手机端 App 需要更新 with 这次不更新 / 更新

## Declined-update log excerpt (first recheck, 07:36)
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
- A second run fixed a script NameError and a third run final_recheck2.py were attempted 07:37-07:40; their GUI clicks did not register because the window was inactive (screenshots unchanged, log shows only startup), so they are not used as behavioral evidence. final_recheck.json holds the last (v2) run json (click-miss, PASS=False); final_recheck.log/v2_full.log reflect those reruns. The first run log/JSON were overwritten by reruns; the excerpt above is preserved verbatim from the captured console output.
- alive_no_crash=True, window_responding=True, quit_exit_code0=True, quit_log_shutdown=True, no_leftover=True (all reruns)
