# STAGE16_FACTS — DroidExtend 3.2.2（阶段 16：跨重启禁用节点虚拟屏恢复 / 错误信息修复）

## 用户与指令
- 用户 m75261（2026-12-21 01:03）贴 3.2.1 日志：开机自动投屏/重试失败「驱动操作没有成功：Microsoft PnP 工具」「准备拓展屏失败: vdd: 设备节点存在，但屏幕未激活」；节点 ROOT\DISPLAY\0001 因前一晚「退出时彻底关闭虚拟屏」(vdd_off_mode=deep) 跨重启被禁用。
- 用户 m75339：「修复吧 然后那些日志开头就要点出修复了什么 详细的日志写在后面就行」→ changelog / notes / 验收报告开头必须先写“修复了什么”摘要，详细日志与证据放后面。
- 用户 m71915：做好直接发布后停下所有任务。用户 m73376：缩短测试时间并定时汇报。
- 发布目标：3.2.2（正式版），3.2.1 可直接程序内更新到 3.2.2。

## 根因
- 3.1.0 去 PowerShell 窗口时把 rust/dx-display/src/vdd.rs 的开关/重启设备节点改为纯 pnputil；2.4.9 与 ≤3.0.2 有 PowerShell 回退（Enable-PnpDevice / Disable-PnpDevice）。
- 跨重启禁用的 VDD 节点（ConfigManagerErrorCode 22 / CM_PROB_DISABLED / Present=True）在提权下 pnputil /enable-device 仍返回退出码 1167「设备没有连接」；PowerShell `Enable-PnpDevice -InstanceId 'ROOT\DISPLAY\0001' -Confirm:$false` 真机验证可恢复（Status Error→OK，Problem 22→0，4.3s）。
- pnputil 输出中文为 OEM 代码页（GBK/936），旧实现按 UTF-8 lossy 解码 → 乱码；GUI 用 first_line() 只取首个非空行 → 只剩「Microsoft PnP 工具」标题行；display.rs extend_inner 丢弃 ensure_on 错误只报「设备节点存在，但屏幕未激活」。

## 代码修复（D:\dsh projects\droid-extend，分支 rust-rewrite，未提交）
- rust/dx-display/src/vdd.rs（+520 行）：run_capture 收集 stdout+stderr 原始字节；经 win32::decode_oem 按 GetOEMCP 解码；clean_pnputil_output 去掉「Microsoft PnP 工具」标题；新增 run_ps_body（隐藏 CREATE_NO_WINDOW 的 powershell.exe -NoProfile -NonInteractive -Command，UTF-8 输出）；新增 run_toggle_nodes/run_restart_nodes：pnputil 失败且非 UAC_CANCELLED(1223)/EXIT_NO_NODE(4) 时打日志「pnputil 没能切换设备状态，改用 PowerShell 再试一次。」并回退 toggle_ps_body/restart_ps_body（按实例 ID Enable/Disable-PnpDevice -Confirm:$false、校验 Status、失败输出 error 标记）；开关超时 30s、重启 40s；重启为禁用+启用+校验 OK；两边都失败时错误里同时保留 pnputil 与 PowerShell 详情。ensure_on 失败返回带「自动启用虚拟屏失败：…」的 message。新增 7 个单测（含 fake pnputil/ps 脚本模拟回退与双失败）。
- rust/dx-display/src/win32.rs（+68 行）：GetOEMCP + MultiByteToWideChar → oem_code_page()/decode_oem()（GBK 字节单测）。
- rust/dx-display/src/display.rs：extend_inner 在 ensure_on 失败且状态非 Ready 时把 ensure.message 拼进错误 `{summary_line}；{detail}`。
- rust/dx-app/src/cli/gui.rs：first_line() 改为 message_summary()（合并全部非空行）；驱动安装/卸载/彻底关闭/禁用节点失败日志输出完整原因；APP_DATE="2026-12-21"。
- assets：changelog_zh.txt/changelog_en.txt 顶部新增 v3.2.2 条目（修复摘要在前）；manual_zh/en.txt 新增 3.2.2 FAQ。
- tools/installer/DroidExtend.iss：AppVer 3.2.2（其它安装器逻辑与 3.2.1 相同）。
- 版本：cargo xtask bump patch → 3.2.2 / versionCode 82；verify-version PASS (24 literals)。

## 产物（已冻结，除 Setup）
- exe：dist/dx-app-3.2.2.exe 5,573,632 B SHA256 50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649（已复制 stage\DroidExtend.exe、stage16\DroidExtend.exe；--version = DroidExtend 3.2.2 (stage 7: gui-app-integration)）。
- APK：dist/DroidExtend.apk 157,987 B SHA256 4f679f7bb6b2f418d043636079bb4e5f244eaebb8cc7f451da2735fa2de26d99（vc82/3.2.2，已 adb install -r 到手机 d1de99c4，dumpsys 确认 82/3.2.2；stage\dist\DroidExtend.apk 同哈希）。
- Setup：**待 README 定稿后构建** `cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- build installer` → dist/DroidExtend-Setup-3.2.2.exe，冻结后不可重建（内嵌 README），大小/SHA256 由 lead 回填（占位 {{SETUP_HASH}} / {{SETUP_SIZE}}）。
- 构建日志：D:\probe_test\stage16\ 下 build_exe.log、build_apk.log（02:03–02:04 重建校验确定性：exe 仍 50723fe4…、APK 仍 4f679f7b…；UTF-16 需转 UTF-8）；build_setup.log 待补；bump.log 未保留（bump patch 于会话重启前完成，由 verify-version PASS 佐证）。

## 验证事实（已发生）
- 门禁 `D:\probe_test\stage16\gates\`（run_gates.py，01:42–01:44）：fmt exit0；clippy exit0；cargo test --offline --workspace exit0 **39 suites / 1473 passed / 0 failed / 4 ignored**；verify-version exit0 `PASS (3.2.2, versionCode 82, 24 literals checked)`；DX_SYSTEM_LANG=en 全 workspace exit0 39/1473/0/4。首轮曾因 clippy dead_code 2 处与 APK 版本未重建失败，已修后全绿。
- 提权扩展屏真机探针 `D:\probe_test\stage16\extend\result.json`：**21/21 PASS**，2026-12-21 01:57:37–01:58:10，经 admin_service 提权，exe 50723fe4。流程：pnputil /disable-device 造禁用态（problem 22）→ 启动 `DroidExtend.exe --data-dir DATA --stream`（extend/1920x1080@60/h264_nvenc/auto_stream/close_action=quit/vdd_off_mode=deep/log_verbose）→ 产品自动启用节点（日志「虚拟屏已重新启用」）→ 拓展屏 `\\.\DISPLAY40 -> 1920x1080@60 at (-1920,0)` → 投屏开始 +6.5s、native +10.0s、first frame +10.0s、stats +18.5s `采集 60 fps · 发送 10.0 Mbps · 手机 收 60 fps / 显示 60 fps · 16 ms`；手机截图 4,058,426 B；流中 display status `{monitors:2, ours:1, state:ready, vdd_enabled:true, node problem 0 OK}`；审计 134 样本 0 可见控制台窗口、0 新增 shell 子进程；WM_CLOSE 1.0s exit 0，日志「收尾完成，退出。」；deep 关闭后节点 problem 22；清理用 PS Enable-PnpDevice rc=0 恢复 enabled/OK。
- 边界：同一次开机内 pnputil /enable-device 直接成功，故 PowerShell 回退未在本轮真机触发（fallback_used=False）；跨重启 1167 场景已另行真机验证 pnputil 失败 1167 + PS Enable-PnpDevice 成功，且由单测/集成测试覆盖回退与双失败。
- 全量镜像 e2e（exe 50723fe4 + APK vc82）：**163/163 PASS**（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22；01:58:48–02:04:54 全量轮，minor1 因用户真实开机自启计划任务 DroidExtend 导致 18/22（环境干扰，非产品缺陷）；经 admin_service 备份并临时移除该任务后 02:08:57–02:09:20 重跑 minor1 22/22，随后恢复任务；合并 summary.json 163/163）。证据 `D:\probe_test\stage11-e2e\evidence\real-full\`（summary.json、summary-all-162of163.json、minor1-run1-contaminated/、mirror120 24/24 等），日志 `D:\probe_test\stage16\e2e-final.log`、`e2e-minor1-rerun.log`。
- 安装器：仅版本号变化；3.2.1→3.2.2 静默升级真机检查由 lead 在 Setup 构建后执行并回填 {{UPGRADE_TEST}}。
- 稳定性：未重跑 40 分钟（用户要求缩短测试；3.1.0 曾提前 21 分钟结束）；如实记录。

## 文档交付（阶段 16）
- 英文版强制成对（AGENTS.md）：中文报告 `docs/阶段16-修复跨重启后虚拟屏无法启用与错误信息.md` ↔ 英文 `docs/STAGE16_FIX_CROSS_REBOOT_VDD_ENABLE_AND_ERRORS.en.md`；`docs/ADR.md` ↔ `docs/ADR.en.md` 新增 ADR-018（索引 + 章节 + 阶段门禁补阶段 16）；`开发日志.md` ↔ `CHANGELOG.en.md` 新增 §82（82.1 修复、82.2 验证、82.3 发布事实占位）；`README.md` ↔ `README.en.md`（及 rust/README.md ↔ rust/README.en.md）更新 3.2.2、阶段 16、修复说明/已知限制/下载文件名；`dist/notes-3.2.2.release.md` 中英双语（--- 分隔，首行 `# DroidExtend 3.2.2 — 阶段 16：修复跨重启后虚拟屏无法启用与错误信息`，无「校验」标题，xtask 自动追加）。
- **开头先写修复摘要**（用户 m75339）：notes/changelog/报告开头先列「修复了什么」，详细日志、证据、文件清单放后面。
- 报告命名与结构参考阶段 15：`docs/阶段15-图标托盘激活与安装目录修复.md`、`docs/STAGE15_ICONS_TRAY_ACTIVATION_INSTALLER.en.md`、`docs/ADR.md` 末尾 ADR-017、`开发日志.md` §81、`dist/notes-3.2.1.release.md`。
- 报告 8 节结构：头字段引用块 → 1 结论与范围（1.1 总体判定、1.2 DoD 对照、1.3 交付物、1.4 不包含）→ 2 背景与根因 → 3 实现 → 4 验证结果（4.1 门禁、4.2 产物、4.3 提权扩展屏真机 21/21、4.4 e2e、4.5 安装器升级、4.6 稳定性、4.7 复核）→ 5 发布（5.1 计划、5.2 发布事实待发布后回填）→ 6 遗留与边界 → 7 证据与复现（7.1 目录、7.2 命令、7.3 冻结哈希）→ 8 验收结论与后续。
- 报告占位符（由 lead 或脚本最终替换，必须清零）：{{GATES_FINAL}}、{{PROBE_FINAL}}、{{E2E_FINAL}}、{{UPGRADE_TEST}}、{{VERIFIER}}、{{SETUP_HASH}}、{{SETUP_SIZE}}、{{NOTES_HASH}}、{{NOTES_SIZE}}、{{ZIP_HASH}}、{{REPORT_HASHES}}、{{RELEASE_FACTS}}、{{BACKFILL}}。发布事实（commit/release id/时间/CI/资产哈希）发布后回填 docs 版；dist 报告快照保留发布时点。
- 文档卫生：UTF-8 无 BOM、LF、无行尾空白、末尾换行、标题不跳级；表格规范。检查器 `D:\probe_test\stage15\check_stage15_docs.py` 可改路径复用。
- 版本/产物命名：安装包 `DroidExtend-Setup-3.2.2.exe`；6 资产：Setup、DroidExtend.apk、dx-app-3.2.2.exe、Stage16-AcceptanceReport-zh.md、Stage16-AcceptanceReport-en.md、Stage16-Evidence-and-Release.zip。

## 证据与发布路径（lead 负责）
- 证据源：`D:\probe_test\stage16\`（gates、extend、e2e-final.log、build 日志、run_gates.py、probe_extend_elev.py、restart/toggle ps1）；e2e 证据 `D:\probe_test\stage11-e2e\evidence\real-full\`；目标 `docs/evidence/stage16/`。
- 发布：lead 提交并 `cargo xtask release 3.2.2 --notes dist/notes-3.2.2.release.md --branch rust-rewrite --asset ...`；CI 后回填。
