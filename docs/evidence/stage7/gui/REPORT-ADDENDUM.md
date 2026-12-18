# Stage 7 evidence addendum（证据补录与对账）

生成：2026-12-19 05:29 +08（lead 整理，基于 stage7-recon 原始探针目录与 stage6-verifier 独立验证报告）。

本文件**不修改**冻结证据 `gui/report.json`、`gui/screenshots/` 原有 53 张截图、`implementation.md`、`verifier-report.md`；只补录原始日志/脚本/缺失截图，并说明报告与归档之间的引用差异，便于发布后独立复核。

## 1. 合并树与冻结指纹（回应 verifier MINOR-1 / 中文报告 OBS-2）

- `gui/report.json` 的 `worktree` 为 `D:\probe_test\droid-extend-s7rs`（分支 stage7-rust），`frozen_artifacts.dx_shell_sources` 是其构建冻结候选 exe `86F66713…B56C`（8,319,488 B，04:57:29）时的**合并前**指纹；5 项 `web_assets` 与合并树逐字节一致。
- 合并树 `D:\probe_test\droid-extend-s7merge`（分支 stage7-merge，基于 `d6e7d25`）对 `rust/dx-shell` 做了 `cargo fmt`，9 个源文件字节不同；stage6-verifier 把 s7rs 原文件在临时目录 `rustfmt` 后与合并树逐字节比对，**10/10 FMT_EQ**（语义零漂移），见 `verifier-report.md` §2。合并树复跑 fmt/clippy/test（**29 段 1243 passed / 0 failed / 0 ignored**）、webui **63 tests OK**、xtask check **37 suites 1243 passed**。
- 因此：**证据行为/截图以冻结候选 exe（s7rs）为准，源码/门禁以合并树（s7merge）为准**；两者差异仅格式化。`docs/evidence/stage7/gates/` 是合并树实测。

## 2. 引用修正映射（回应 verifier MINOR-2 / OBS-3）

| report.json 引用 | 归档实际情况 | 处理 |
|---|---|---|
| W3 `t4_about.png` | 原目录无此文件，实际文件为 `t4_about_prog.png`（关于本程序 modal） | 本 addendum 映射；归档沿用 `t4_about_prog.png` |
| W5 `t7n_manual_page.png` | 原探针目录存在（设置→使用说明页），原归档漏拷 | 已补录到 `gui/screenshots/t7n_manual_page.png`；`t7n_manual_modal.png` 为最终使用说明 reading 视图 |
| S1 `shell-smoke\shell_window*.png` | 原探针目录 `D:\probe_test\stage7\shell-smoke\` 存在，原归档漏拷 | 已补录到 `gui/screenshots/shell-smoke/`（6 张）与 `gui/logs/shell-smoke.log`、`gui/scripts/shell-*.py` |
| `t6_cancel.png` | 点击「取消」后恢复到主界面的截图（状态正确、名称略有误导） | 说明保留，见 verifier OBS |
| `t7m_changelog.png` | 实际是「关于 DroidExtend」模态（含版本行 v3.0.0-beta.6） | 说明保留，见 verifier OBS |

## 3. W4 真机流式全链路证据补录（回应 verifier MINOR-2）

归档的 53 张截图中，`t7b_*`/`t7d_stream.png` 记录了早期尝试：`tools/ffmpeg/bin/ffmpeg.exe` 未找到导致 ddagrab/gdigrab 启动失败（**失败中间态，不作为成功证据**）。随后修复 ffmpeg 路径并重跑 `t7j_live_quit.py`，真实链路成功，证据如下：

- 原始日志：`gui/logs/data4-DroidExtend.log`（50,437 B，SHA-256 `424CEAD0676B115F23F63681D8C421D6F21BEE37F22B7D250F0A129502DAC548`，来自 `D:\probe_test\stage7\dx-app-gui\data4\DroidExtend.log`，未改动拷贝），覆盖 20:43–21:05 的 W4/W5/W6 窗口。关键行（1-based）：
  - L546 `20:50:28 [INFO] 镜像模式：采集 \\.\DISPLAY1 (NVIDIA GeForce RTX 5070 Laptop GPU) 2560x1600`
  - L550 `20:50:31 [INFO] APK 已是最新（手机 3.0.0-beta.7 / versionCode 72，这里 3.0.0-beta.7）`
  - L555–L557 `触摸通道监听 127.0.0.1:27184` / `触摸控制已开启（点按/拖动/双指滚动/双指轻点=右键）` / `=== 投屏已开始：mirror 1920x1080@60 \\.\DISPLAY1 ===`
  - L565 `20:50:33 [INFO] 编码器 libx264 / 采集 gdigrab`
  - L571 `20:50:33 [INFO] 手机: first frame rendered to the surface`
  - L572 `20:50:44 [INFO] 采集 59 fps · 发送 1.4 Mbps · 手机 收 60 fps / 显示 60 fps · 16 ms`
  - L573 `20:50:51 [INFO] window hidden to tray`（隐藏到托盘后流式继续；由 `t7g_restored_stream.png`/`t7h_stopped.png` 与 `t7j` 脚本对应）
- 成功态截图：`gui/screenshots/t7j_stream.png`（20:50:36，界面显示投屏中）、`t7j_main.png`（启动前）、`t7j_ask.png`（关闭询问）；`t7j_live_quit.py` 已补录到 `gui/scripts/`。
- W4 报告声称的「收进托盘后采集继续+日志增长」「停止→会话已停止」「退出→已撤掉 adb 端口转发」：见日志 L573 之后与 `t7f/t7g/t7h/t7z` 截图及对应脚本（`t7g_tray_stream.py`、`t7h_stop_quit.py`、`t7z_quit.py`）。`t7h_stopped.png` 为停止后状态。
- 结论：W4 的真实成功链路（adb + 手机 APK 3.0.0-beta.7 vc72 + x264 + gdigrab + mirror + 触摸通道 + 隐藏托盘）现由原始日志 + `t7j_stream.png` 独立支撑；`t7b/t7d` 的失败中间态保留为排障记录。

## 4. 补录文件清单

- `gui/logs/data4-DroidExtend.log`、`gui/logs/shell-smoke.log`
- `gui/scripts/`：`t7j_live_quit.py`、`t7b_mirror.py`、`t7c_update_app.py`、`t7d_shot.py`、`t7f_set_testnotify.py`、`t7g_tray_stream.py`、`t7h_stop_quit.py`、`t7k_geom.py`、`t7n_manual.py`、`t7n_manual2.py`、`t7z_quit.py`、`common.py`、`settings.json`、`shell-*.py`（7 个）
- `gui/screenshots/`：`t7n_manual_page.png`、`t7j_main.png`、`t7j_ask.png`、`t7i_main.png`、`t7i_stream_live.png`、`t7i_ask_live.png`、`t7b_start1.png`、`t7b_after_update.png`、`t7b_streaming.png`；`gui/screenshots/shell-smoke/`：`ask_close_modal.png`、`shell_window.png`、`shell_window_after_click.png`、`theme_light.png`、`theme_look.png`、`theme_settings.png`

## 5. 仍未独立复核项（与 verifier 报告一致）

- extend/VDD、真实系统关机、DWM 暗色标题栏视觉、托盘真实鼠标菜单点击、多屏/多 DPI、无 WebView2 Runtime 降级、release 构建与发版（本阶段冻结候选为 debug 构建）、autostart 真窗点选、旧 pywebview 宿主真跑回归。
- W5/W6 与 S1 的原始日志：`data4-DroidExtend.log` 覆盖 W5 几何/版本行与 W6 干净退出（见 20:58/21:00 段）；`shell-smoke.log` 为独立壳观察。
- 本 addendum 由 lead 整理，不替代 stage6-verifier 的 PASS 结论与其 UNVERIFIED 清单。