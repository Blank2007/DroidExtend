# Stage 14 Evidence Summary — DroidExtend 3.2.0

生成：2026-12-20；目标版本 3.2.0（正式版，versionCode 80）；基线 3.1.0 / 阶段 13。

归档载荷 194 个文件、21,079,692 字节（不含 MANIFEST 与生成时自计的 INVENTORY）；生成文件 SUMMARY.md/EVIDENCE-INDEX.md/INVENTORY.txt 一并入包。

| 分组 | 文件数 | 字节 |
|---|---|---|
| build: 产物哈希/构建日志 | 17 | 28,962 |
| gates: 最终门禁日志（fmt/clippy/tests/verify-version/en-locale）与首轮 xtask-check 环境挂起记录 | 15 | 530,944 |
| probe/ui-actions: GUI 动作探针 19/19（最终 exe） | 14 | 614,306 |
| probe/linkspeed: 链路测速探针 8/8（最终 exe） | 6 | 119,931 |
| probe/update-network: WinHTTP IE 代理/网络实测日志 | 4 | 7,018 |
| update-chain: 真实更新链 3.0.9 测试构建 → 3.1.0（27/28，唯一 FAIL 为预期 N/A） | 15 | 331,180 |
| e2e: 全量真机镜像测试 163/163（最终 exe） | 59 | 15,872,056 |
| stability: 稳定性说明（本阶段未重跑 40 分钟） | 1 | 701 |
| release: 发布时快照（README 中英 + notes-3.2.0 + 快照说明） | 3 | 131,132 |
| scripts: 探针/门禁/更新链/归档脚本 | 11 | 115,706 |
| evidence 顶层 | 1 | 46,556 |
| 报告: 中文/英文验收报告 | 2 | 90,964 |
| 发布说明: notes-3.2.0.release.md | 1 | 22,712 |
| 冻结源文件: 源码/配置/ADR/README/日志/许可 | 45 | 3,167,524 |

## 关键结论（2026-12-20 16:51 冻结，发布前）

- 需求（m72225/m72237）：3.0.2 点「检查更新」报 E_UNIMPLEMENTED；用户要求所有历史功能像 2.4.x 一样完整可用。本阶段补齐 5 个 act：checkUpdate、installUpdate、linkspeed、cursorCheck、installUsbDriver。用户仍装 3.0.2，需手动安装一次 3.2.0 后程序内更新才可用。
- 实现：dx-update（WinHTTP FFI + IE 系统代理兜底、GitHub Releases 查询/预发布排序/资产选择/SHA-256+size+MZ+白名单/进度与取消/apply_update.ps1 交接）；dx-app cli/tools.rs（链路测速 6 s + 码率上限自动下调、15 个系统光标读取与报告 ZIP、USB 驱动安装/指引）；gui.rs 更新检查/下载/自动检查/托盘通知/quit_for_update；dx-shell wants_quit 轮询；stage7_cli 新测试；assets changelog/manual；APP_DATE=2026-12-20。
- 门禁（gates/，gates-final 15:47–15:48 + tests-en 16:32）：fmt/clippy/verify-version/tests-en-stage7 均 exit 0；cargo test --workspace 39 suites / 1,458 passed / 0 failed / 4 ignored；DX_SYSTEM_LANG=en 全量 39/1,458/0/4；verify-version 3.2.0 / vc80 / 24 literals。首轮 gates 的 xtask-check 因 rust\target\xtask-tmp 低完整性目录导致 dx-update 安装测试挂起（ENV-1 环境限制，非产品缺陷；最终轮未重跑 xtask check，如实记录）。
- 冻结产物（build/ARTIFACTS.txt）：exe 5,450,240 B d8b829f3…（15:32:25，fmt 后两次构建同哈希）；APK 157,987 B 37064405…（vc80/3.2.0）；Setup 28,322,162 B 74f1c6d5…（16:45:36 冻结，内嵌 16:41 README）；3.0.9 测试构建 5,450,240 B 7f36b6db…。
- 探针（最终 exe d8b829f3）：probe_ui_actions_final.py 19/19（自动检查/手动检查/光标报告 15 光标 47 条目/USB 缺包提示+打开页面/测速/优雅退出；首轮 17/19 因既有 Edge 窗口 OBS-8）；probe_linkspeed_final.py 8/8（505.4 Mbps → 建议上限 379，单条自动下调日志，settings bitrate=379）。
- 全量真机镜像 e2e（15:49:12–15:55:35，最终 exe）：163/163（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22）。
- 真实更新链（16:19:44–16:21:40）：3.0.9 测试构建 → 已发布 3.1.0，27/28（唯一 FAIL 为已发布 3.1.0 旧构建无自动检查日志，预期 N/A）；下载 28,168,109 B Setup → SHA-256 校验 → apply_update.ps1 → 1 次 UAC → 静默安装 → 重启 3.1.0（a3d1daaf…）→ 清理安装包与脚本；settings 保留。3.2.0 发布后补测 3.0.9→3.2.0。
- 稳定性：按用户要求缩短验证，未重跑 40 分钟（沿用阶段 13 的 1,260 s/2,400 s 提前结束记录，见 stability/README.md）。
- 复核：verifier-report.md 带条件 PASS（BLOCKER 0、MAJOR 0；原 MAJOR-1 归 ENV-1；MINOR-1 linkspeed 日志级别 info vs 旧 ok/err 文案一致；MINOR-2 3.2.0 发布后补测与归档边界；OBS-1..8 + NIT-1）。独立复跑 dx-update+dx-app 256 passed / 0 failed / 4 ignored。
- 发布：发布前快照；release commit/tag/URL、6 资产 SHA256 与 CI 结论发布后回填 docs 报告 §5.2、release/release-record.md 与开发日志 §80.3，不重写本 ZIP。
