# Stage 13 Evidence Summary — DroidExtend 3.1.0

生成：2026-12-20；目标版本 3.1.0（正式版，versionCode 79）；基线 3.0.2 / 阶段 12。

归档载荷 174 个文件、24,885,584 字节（不含 MANIFEST 与生成时自计的 INVENTORY）；生成文件 SUMMARY.md/EVIDENCE-INDEX.md/INVENTORY.txt 一并入包。

| 分组 | 文件数 | 字节 |
|---|---|---|
| build: 产物哈希/构建日志 | 5 | 14,331 |
| e2e: 全量真机测试（mirror 163/163 证据 61 文件） | 61 | 15,950,198 |
| gates: 门禁日志（fmt/clippy/tests/xtask-check/verify-version/en-locale） | 7 | 301,991 |
| probe/verbose: mirror 简洁/完整日志探针 28/28 | 12 | 424,583 |
| probe/native-verbose: native/NVENC 日志与无窗口审计 34/34 | 10 | 496,043 |
| release: 发布时快照（README 中英 + notes-3.1.0） | 3 | 122,489 |
| scripts: 探针/门禁/稳定性/归档脚本 | 13 | 167,228 |
| stability: GUI 稳定性（1260 s / 2400 s 提前结束） | 8 | 199,578 |
| uac-extend: 扩展屏 UAC 自提权真机 21/22 + 手动关窗 5/5 | 7 | 4,081,730 |
| evidence 顶层 | 1 | 21,212 |
| 报告: 中文/英文验收报告 | 2 | 77,348 |
| 发布说明: notes-3.1.0.release.md | 1 | 21,852 |
| 冻结源文件: 源码/配置/ADR/README/日志/许可 | 44 | 3,007,001 |

## 关键结论（2026-12-20 03:00 冻结，发布前）

- 需求（m69888/m70017）：启动时只自动请求一次 UAC；不要 PowerShell/cmd 窗口；日志默认回到 2.x 简洁输出、可选完整日志。实现：win.rs 启动自提权（--no-elevate 可跳过）、vdd.rs 原生 pnputil 隐藏执行、全部子进程 CREATE_NO_WINDOW、托盘原生气泡；dx-core 本地时间 + 两级日志，log_verbose 默认 false（ADR-015）。
- 门禁（gates/，02:51–02:53）：fmt/clippy/xtask-check/verify-version/tests-en 均 exit 0；cargo test --workspace 39 suites / 1,388 passed / 0 failed / 0 ignored；verify-version 3.1.0 / vc79 / 24 literals。
- 冻结产物（build/ARTIFACTS.txt）：exe 4,901,888 B a3d1daaf…、APK 157,987 B 628d1270…（vc79）、Setup 28,168,109 B 4657defd…（02:57 冻结）。
- 探针：mirror probe_verbose2.py 28/28；native/NVENC + 无窗口审计 probe_native_verbose.py 34/34（869 次窗口采样零可见控制台/shell 窗口）。
- 全量真机 e2e（最终 exe，mirror --no-elevate）：首轮 162/163（mirror120 瞬时 94 fps），重跑 mirror120 24/24，合计 163/163。
- 扩展屏 UAC 自提权真机（用户点 consent 一次）：探针 21/22（唯一失败为非提权探针 WM_CLOSE 被 UIPI 拦截）；用户手动关窗 5/5；consent.exe 全程 1 次、流中与关窗 0 次；采集 60 fps · 发送 9.4 Mbps · 手机 收 60 fps / 显示 60 fps · 17 ms；关窗后驱动关闭、无残留。
- 稳定性：1260 s / 2400 s 提前结束（用户要求尽快发布），43 采样存活、4 次交互正常；未宣称 40 分钟通过。
- 复核：verifier-report.md 带条件 PASS（BLOCKER 0）；MAJOR-1（xtask 版本号碰撞测试）已修、MINOR-1（CLI Logger 仍 UTC+[INFO]）接受留 3.1.1、MINOR-2 误判已澄清。
- 发布：发布前快照；release commit/tag/URL、6 资产 SHA256 与 CI 结论发布后回填 docs 报告 §5.2、release/release-record.md 与开发日志 §79，不重写本 ZIP。
