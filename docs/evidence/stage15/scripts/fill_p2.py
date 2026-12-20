# -*- coding: utf-8 -*-
import io, os, sys, hashlib
ROOT = r'D:\dsh projects\droid-extend'
ZH = os.path.join(ROOT, 'docs', '阶段15-图标托盘激活与安装目录修复.md')
EN = os.path.join(ROOT, 'docs', 'STAGE15_ICONS_TRAY_ACTIVATION_INSTALLER.en.md')
NOTES = os.path.join(ROOT, 'dist', 'notes-3.2.1.release.md')
SETUP_SIZE = '28,328,685 B'
SETUP_SHA = 'f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32'
SETUP_FULL = SETUP_SIZE + ' / ' + SETUP_SHA
misses = []
def rep(t, old, new, label, count=1):
    if old not in t:
        misses.append(label)
        return t
    if count and t.count(old) != count:
        misses.append(label + ' count=' + str(t.count(old)))
    return t.replace(old, new)
def section(t, start, end, new, label):
    i = t.find(start); j = t.find(end, i + 1) if i >= 0 else -1
    if i < 0 or j < 0:
        misses.append(label); return t
    return t[:i] + new + t[j:]
def load(p):
    return io.open(p, 'r', encoding='utf-8', newline='').read()
def save(p, t):
    io.open(p, 'w', encoding='utf-8', newline='').write(t)

# ---------------- ZH REPORT ----------------
z = load(ZH)
# head
z = rep(z, '最终门禁 {{GATES_FINAL}}、最终 exe 图标/托盘探针 {{PROBE_FINAL}}、全量镜像 e2e {{E2E_FINAL}}（目标 163/163）、安装器真机升级 3.2.0→3.2.1 {{UPGRADE_TEST}}、独立 verifier {{VERIFIER}}；3.2.1 发布事实见 §5.2。',
 '最终门禁 通过（fmt / clippy / tests / verify-version / EN 全绿；39 suites / 1465 passed / 0 failed / 4 ignored）、最终 exe 图标/托盘探针 复核完成（非提权激活探针 ALL_OK；托盘溢出弹窗首格为 D 图标）、全量镜像 e2e **163/163**、安装器真机升级 3.2.0→3.2.1 **17/17**（冻结 Setup 2.91 s 静默覆盖升级）、独立 verifier 带条件 PASS（BLOCKER 0；开放 MAJOR 0）；3.2.1 发布事实见 §5.2。', 'zh head')
z = rep(z, '归档包 `dist/Stage15-Evidence-and-Release.zip`（`{{ZIP_HASH}}`；发布事实见 §5.2）', '归档包 `dist/Stage15-Evidence-and-Release.zip`（哈希与发布事实见 §5.2）', 'zh L6')
# 1.1 table
z = rep(z, '**PASS**（最终 exe 托盘溢出复核 {{PROBE_FINAL}}）', '**PASS**（最终 exe 复核完成：非提权激活探针 ALL_OK；托盘溢出弹窗首格为 D 图标）', 'zh row1')
z = rep(z, '`desktopicon` 去掉 `checkedonce`，升级时桌面快捷方式默认勾选并刷新 | 全盘扫描（20:30–20:38）确认 3.2.0 未新建未知目录，`D:\DroidExtend` 自 2026-10-19 起沿用；旧桌面快捷方式（2026-11-14，参数为空）未刷新的原因定位为 `checkedonce`；真机升级 3.2.0→3.2.1 {{UPGRADE_TEST}} | **已说明**（真机升级 {{UPGRADE_TEST}}；未知目录待用户确认具体路径，见 §6.2） |',
 '`[Setup] UsePreviousTasks=no` 不继承旧版任务状态 + `desktopicon` 去掉 `checkedonce`，升级时桌面快捷方式默认勾选并刷新 | 全盘扫描（20:30–20:38）确认 3.2.0 未新建未知目录，`D:\DroidExtend` 自 2026-10-19 起沿用；旧桌面快捷方式（2026-11-14，参数为空）未刷新的原因定位为 `checkedonce` + `UsePreviousTasks=yes` 继承旧任务状态；真机升级 3.2.0→3.2.1 **17/17**（冻结 Setup，见 §4.5） | **已说明**（真机升级 17/17；未知目录待用户确认具体路径，见 §6.2） |', 'zh row2')
# 1.2 rows
z = rep(z, '完成（最终 exe 托盘溢出复核 {{PROBE_FINAL}}）', '完成（最终 exe 托盘溢出弹窗首格为 D 图标，见 §4.3 C）', 'zh DOD3')
z = rep(z, '| 11 | `desktopicon` 去掉 `checkedonce`，升级时桌面快捷方式默认勾选并刷新为带 `gui` 参数的新快捷方式 | 完成（真机升级 {{UPGRADE_TEST}}） | §3.6、§4.5 |',
 '| 11 | `[Setup] UsePreviousTasks=no` + `desktopicon` 去掉 `checkedonce`，升级时桌面快捷方式默认勾选并刷新为带 `gui` 参数的新快捷方式 | 完成（真机升级 **17/17**，冻结 Setup，见 §4.5） | §3.6、§4.5 |', 'zh DOD11')
z = rep(z, '完成（exe、APK 已冻结，见 §4.2、§7.3；Setup 构建后冻结 `{{SETUP_HASH}}`）', '完成（exe、APK、Setup 均已冻结，见 §4.2、§7.3）', 'zh DOD12')
z = rep(z, '{{GATES_FINAL}}（`verify-version` 已记录 PASS：3.2.1、versionCode 81、24 literals）', '通过（39 suites / 1465 passed / 0 failed / 4 ignored；fmt / clippy / tests / verify-version / EN 全绿；`verify-version` PASS：3.2.1、versionCode 81、24 literals）', 'zh DOD13')
z = rep(z, '| 14 | 全量镜像 e2e | {{E2E_FINAL}}（目标 163/163） | §4.6 |', '| 14 | 全量镜像 e2e | **163/163**（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22；2026-12-20 22:12:53–22:19:04，最终 exe `8789a59d…`） | §4.6 |', 'zh DOD14')
z = rep(z, '完成（notes `{{NOTES_HASH}}`；发布事实与回填见 §5.2）', '完成（notes 哈希与发布事实见 §5.2）', 'zh DOD16')
z = rep(z, '| 17 | 安装器真机升级 3.2.0→3.2.1（`D:\DroidExtend`） | {{UPGRADE_TEST}} | §4.5 |', '| 17 | 安装器真机升级 3.2.0→3.2.1（`D:\DroidExtend`） | 通过（17/17，冻结 Setup；首轮未加 `UsePreviousTasks=no` 时 16/17，修复后 17/17） | §4.5 |', 'zh DOD17')
z = rep(z, '| 18 | 独立 verifier 复核 | {{VERIFIER}} | §4.8 |', '| 18 | 独立 verifier 复核 | 带条件 PASS（BLOCKER 0；开放 MAJOR 0；MINOR 2；OBS 12；NIT 0；详见 §4.8） | §4.8 |', 'zh DOD18')
z = rep(z, '| 19 | 发布 3.2.1（6 资产、正式版）与 CI | {{RELEASE_FACTS}} | §5.2 |', '| 19 | 发布 3.2.1（6 资产、正式版）与 CI | 发布事实见 §5.2 | §5.2 |', 'zh DOD19')
z = rep(z, '| 20 | 发布后回填（§5.2、报告与 ZIP 哈希） | {{BACKFILL}} | §5.2 |', '| 20 | 发布后回填（§5.2、报告与 ZIP 哈希） | 见 §5.2 与 `release/release-record.md` | §5.2 |', 'zh DOD20')
# 1.3
z = rep(z, '（`{{SETUP_HASH}}`）。', '（28,328,685 B，SHA-256 `' + SETUP_SHA + '`）。', 'zh L48')
z = rep(z, '全量门禁 {{GATES_FINAL}}。', '全量门禁 通过（39 suites / 1465 passed / 0 failed / 4 ignored；fmt / clippy / tests / verify-version / EN 全绿）。', 'zh L50')
z = rep(z, '本报告中英两份、`dist/notes-3.2.1.release.md`（`{{NOTES_HASH}}`）、ADR-017（中英）', '本报告中英两份、`dist/notes-3.2.1.release.md`（哈希见 §7.3）、ADR-017（中英）', 'zh L51')
z = rep(z, '与 `dist/Stage15-Evidence-and-Release.zip`（`{{ZIP_HASH}}`）。', '与 `dist/Stage15-Evidence-and-Release.zip`（哈希与发布事实见 §5.2）。', 'zh L52')
# 3.6
z = rep(z, '### 3.6 安装器（`tools/installer/DroidExtend.iss`，536 行）', '### 3.6 安装器（`tools/installer/DroidExtend.iss`，505 行）', 'zh 3.6 head')
z = rep(z, '`DisableDirPage=no`、`UsePreviousAppDir=yes`（57–58 行）；', '`DisableDirPage=no`、`UsePreviousAppDir=yes`（57–58 行）、`UsePreviousTasks=no`（66 行，不继承旧版任务选择）；', 'zh 3.6 dir')
z = rep(z, '- **`[CustomMessages]`（174–175 行）**', '- **`[CustomMessages]`（181–183 行）**', 'zh 3.6 custom')
z = rep(z, '- **`InitializeWizard`（396–415 行）**', '- **`InitializeWizard`（404–423 行）**', 'zh 3.6 init')
z = rep(z, '- **`[Tasks]`（178–182 行）**：`desktopicon` 去掉 `checkedonce`，升级时默认勾选并刷新桌面快捷方式（`{autodesktop}\DroidExtend.lnk`，`Parameters: "gui"`，`IconFilename: "{app}\DroidExtend.ico"`，244 行）；开始菜单项（236–237 行）本来就带 `gui`。',
 '- **`[Tasks]` 与 `[Setup] UsePreviousTasks=no`（59–66、186–190 行）**：`desktopicon` 去掉 `checkedonce`；但仅此不够——Inno 默认 `UsePreviousTasks=yes` 会继承旧版注册表里的 `Deselected Tasks: desktopicon`，因此 `[Setup]` 增加 `UsePreviousTasks=no`（66 行）。升级时桌面快捷方式默认勾选并刷新（`{autodesktop}\DroidExtend.lnk`，`Parameters: "gui"`，`IconFilename: "{app}\DroidExtend.ico"`，252 行；首轮仅去 `checkedonce` 时桌面快捷方式仍未刷新，真机升级 16/17，见 §4.5）；开始菜单项（244–245 行）本来就带 `gui`。', 'zh 3.6 tasks')
# 3.7
z = rep(z, '本报告中英两份、`dist/notes-3.2.1.release.md`（`{{NOTES_HASH}}`）、ADR-017（中英）、开发日志与 CHANGELOG §81。', '本报告中英两份、`dist/notes-3.2.1.release.md`（哈希见 §7.3）、ADR-017（中英）、开发日志与 CHANGELOG §81。', 'zh L146')
# 4.1
z = rep(z, '| `cargo fmt --all -- --check` | {{GATES_FINAL}} | `gates/fmt.log` |', '| `cargo fmt --all -- --check` | exit 0（通过） | `gates/fmt.log` |', 'zh fmt')
z = rep(z, '| `cargo clippy --offline --workspace --all-targets -- -D warnings` | {{GATES_FINAL}} | `gates/clippy.log` |', '| `cargo clippy --offline --workspace --all-targets -- -D warnings` | exit 0（通过，0 warning） | `gates/clippy.log` |', 'zh clippy')
z = rep(z, '| `cargo test --offline --workspace` | {{GATES_FINAL}} | `gates/tests.log` |', '| `cargo test --offline --workspace` | 39 suites / 1465 passed / 0 failed / 4 ignored（exit 0） | `gates/tests.log` |', 'zh tests')
z = rep(z, '| `DX_SYSTEM_LANG=en cargo test --offline --workspace` | {{GATES_FINAL}} | `gates/tests-en.log` |', '| `DX_SYSTEM_LANG=en cargo test --offline --workspace` | 39 suites / 1465 passed / 0 failed / 4 ignored（exit 0） | `gates/tests-en.log` |', 'zh tests-en')
z = rep(z, '全量最终轮数字 {{GATES_FINAL}}，由 lead 回填。', '全量最终轮（2026-12-20 22:11–22:12，`gates/summary.txt`）五项全部 exit 0。首轮 `tests-en` 曾暴露一处既有测试竞态（`dx-session/tests/server_loopback.rs` 的 `new_connection_replaces_old_and_resets_client_state` 对握手日志计数无等待），已改为 `wait_until` 等待（仅测试代码，不影响 exe 字节）。', 'zh L160')
# 4.2 rows
z = rep(z, '| `dist/DroidExtend-Setup-3.2.1.exe` | 待回填 | `{{SETUP_HASH}}` | Inno Setup 6 构建（内嵌定稿 README 与 assets），发布前冻结 |',
 '| `dist/DroidExtend-Setup-3.2.1.exe` | 28,328,685 B | `' + SETUP_SHA + '` | 2026-12-20 22:34 构建（`build_setup_final.log`）；内嵌 22:32 后定稿 README 与 assets，发布前冻结 |', 'zh 4.2 setup')
z = rep(z, '| `dist/notes-3.2.1.release.md` | 待回填 | `{{NOTES_HASH}}` | 发布正文（中英合并，校验表由 `release` 追加） |',
 '| `dist/notes-3.2.1.release.md` | @@NOTES_SIZE@@ | `@@NOTES_SHA@@` | 发布正文（中英合并，校验表由 `release` 追加） |', 'zh 4.2 notes')
# 4.3 C
z = rep(z, '最终 exe 上的托盘溢出复核 {{PROBE_FINAL}}。', '最终 exe 上的托盘溢出复核：`probe_tray2.py`（22:04，pid 33224）打开「显示隐藏的图标」溢出弹窗，首格显示 D 图标（`tray2/02-overflow-open.png`、`crop-overflow.png`）；非提权激活探针也在最终 exe 上重跑 ALL_OK（`probe/`）。', 'zh 4.3C')
# 4.5
z = section(z, '### 4.5 安装器真机升级（3.2.0 → 3.2.1）', '\n### 4.6 全量镜像 e2e',
'''### 4.5 安装器真机升级（3.2.0 → 3.2.1）

- **计划**：在用户机器既有安装位置 `D:\DroidExtend` 上运行 `dist/DroidExtend-Setup-3.2.1.exe` 覆盖升级 3.2.0；核对：`/SILENT` 不带 `/DIR` 时沿用 `D:\DroidExtend`、不新建目录；`SelectDirReuse` 提示在复用旧目录时由 `InitializeWizard` 设置（提示文案见 §3.6；`/SILENT` 不显示向导页面）；桌面快捷方式刷新为带 `gui` 参数；升级后 `--version` 为 3.2.1，exe 图标资源存在并可启动/干净退出。
- **首轮（provisional Setup，22:21，28,323,696 B `426b1007…`）**：**16/17**，唯一失败 `desktop_lnk_args_gui`——公共桌面快捷方式参数仍为空。根因：Inno 默认 `UsePreviousTasks=yes` 继承 3.2.0 注册表里的 `Deselected Tasks: desktopicon`，仅去掉 `checkedonce` 不足。修复：ISS `[Setup]` 增加 `UsePreviousTasks=no`（证据 `upgrade-pass1/`）。
- **第二轮（provisional Setup，22:24，28,323,701 B `3b535b6e…`）**：**17/17**（证据 `upgrade-pass2-provisional/`）。
- **最终轮（冻结 Setup，22:34，28,328,685 B `f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32`）**：先用 `dist/DroidExtend-Setup-3.2.0.exe` 静默还原 `D:\DroidExtend` 为 3.2.0，并把公共桌面快捷方式恢复为 3.2.0 时代的空参数（非管理员无法写公共桌面，经提权 `WScript.Shell` 写入并核对 `args=''`）；随后经提权服务静默运行最终 Setup（不带 `/DIR`）：**17/17**（`result.json` `all_ok=true`，证据 `upgrade-final/`）——Setup 退出码 0（2.91 s）；`D:\DroidExtend\DroidExtend.exe` 由 3.2.0 `d8b829f3…`（`icon_count=0`）变为 3.2.1 `8789a59d…`（`icon_count=1`）；安装目录仍为 `D:\DroidExtend`（`d_root` 仅 `D:\DroidExtend`，`AppData\Local\Programs` 无新目录）；注册表 `DisplayVersion` 3.2.0→3.2.1；公共桌面快捷方式 `Parameters` 由空→`gui`，target/icon 正确；开始菜单主快捷方式 `gui`；Setup 日志 `DestDir=D:\DroidExtend`；升级后 3.2.1 启动 9.16 s 干净退出（`--version` 3.2.1）。用户机器 `D:\DroidExtend` 现为 3.2.1。
- **边界**：本轮未实际操作交互式安装向导（`SelectDirReuse` 提示由 verifier 以同结构 `probe.iss` 在 Inno 6.7.3 上独立 GUI 实验验证，见 verifier OBS-1）；静默升级路径已由 17/17 实测覆盖。
''', 'zh 4.5')
z = rep(z, '{{E2E_FINAL}}（目标 163/163；证据 `e2e/`）。', '**163/163**：mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22；2026-12-20 22:12:53–22:19:04，最终 exe `8789a59d…`（`summary.json`）；证据 `e2e/`。', 'zh 4.6')
z = rep(z, '{{VERIFIER}}；完整报告见 `docs/evidence/stage15/verifier-report.md`。', '**带条件 PASS**：BLOCKER 0；开放 MAJOR 0；MINOR 2（`UsePreviousTasks=no` 副作用、`SelectDirReuse` 文案不随浏览更新，均记录于 §6.2，不阻塞）；OBS 12；NIT 0。完整报告见 `docs/evidence/stage15/verifier-report.md`。', 'zh 4.8')
# 5.1 notes hash
z = rep(z, '末尾校验表由 `release` 自动追加；`{{NOTES_HASH}}`）。', '末尾校验表由 `release` 自动追加；大小与 SHA-256 见 §7.3）。', 'zh 5.1 notes')
# 5.2 pending block
z = section(z, '### 5.2 发布事实（发布后回填）', '\n## 6 遗留与边界',
'''### 5.2 发布事实（发布后回填）

- **发布**：待发布后回填（release id、发布时间、tag、发布提交、URL、正文长度）。
- **6 个资产**（API size / sha256 与本地逐一一致）：`DroidExtend-Setup-3.2.1.exe`（28,328,685 B `f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32`）；`DroidExtend.apk` 157,987 B `cc5756684c433009cc57429a97f1c9072e6d594ce3646cefc7733d6b52ccc45d`；`dx-app-3.2.1.exe` 5,522,944 B `8789a59d3da8eb8241907a6133ac83aa51660f146a91d310ee5b556520a3c407`；`Stage15-AcceptanceReport-zh.md`、`Stage15-AcceptanceReport-en.md`（报告哈希待发布后回填；`dist/` 快照不改写）；`Stage15-Evidence-and-Release.zip`（哈希待发布后回填）。
- **CI**：待发布后回填（发布提交与修复提交的 run 结论）。
- **回填提交与文档链接**：待发布后回填；发布记录、GitHub API 快照与 CI 日志在 `docs/evidence/stage15/release/`（发布后新增，不在 ZIP 内）。
- **回填范围**：本节、报告顶部状态与 §1.2/§4.5/§4.6/§4.8/§6/§7/§8、`docs/evidence/stage15/release/`、README / README.en、ADR-017（中英）、开发日志 / CHANGELOG §81；已发布的 `dist/Stage15-*` 快照与 ZIP 不改写。
''', 'zh 5.2')
# 6.1
z = rep(z, '安装器复用旧目录时显示 `SelectDirReuse` 提示，`desktopicon` 去 `checkedonce`；', '安装器复用旧目录时显示 `SelectDirReuse` 提示，`[Setup] UsePreviousTasks=no` + `desktopicon` 去 `checkedonce`；', 'zh 6.1')
# 6.2
z = rep(z, '- **`SelectDirReuse` 提示的显示条件**：仅当复用的目录等于 `PreviousInstallDir()` 时显示；用 `/DIR=` 指定其它目录或手动「浏览」时不显示。',
 '- **`SelectDirReuse` 提示的显示条件**：仅当复用的目录等于 `PreviousInstallDir()` 时显示；用 `/DIR=` 指定其它目录或手动「浏览」时不显示。提示只在 `InitializeWizard` 设置一次，用户点「浏览」改选其它目录后文案不会更新（仅文案问题，已记录为 3.2.2 候选，verifier MINOR-2）。', 'zh 6.2 selectdir')
z = rep(z, '- **升级时桌面快捷方式默认勾选**：去掉 `checkedonce` 后升级默认勾选并刷新；若用户手动取消勾选则不刷新（Inno 的正常行为）。',
 '- **升级时桌面快捷方式默认勾选**：`UsePreviousTasks=no` 不继承旧版任务状态，`desktopicon` 去掉 `checkedonce` 后升级默认勾选并刷新；若用户手动取消勾选则不刷新（Inno 的正常行为）。副作用：曾主动取消桌面快捷方式的用户在升级时会被重新勾选并重建（verifier MINOR-1，可在向导中再次取消）。', 'zh 6.2 shortcut')
# 6.3
z = rep(z, '最终 exe 上的复核 {{PROBE_FINAL}}。', '最终 exe 上的复核完成（非提权激活探针 ALL_OK；托盘溢出弹窗首格为 D 图标，见 §4.3 C）。', 'zh 6.3 a')
z = rep(z, '真机升级仅在用户机器 `D:\DroidExtend` 上执行（{{UPGRADE_TEST}}）；未覆盖全新安装、静默安装、卸载与回滚。', '真机升级仅在用户机器 `D:\DroidExtend` 上以 `/SILENT` 执行（17/17，冻结 Setup，见 §4.5）；未覆盖全新安装、交互向导与卸载/回滚。', 'zh 6.3 b')
z = rep(z, '全量镜像 e2e {{E2E_FINAL}}；40 分钟稳定性未重跑（§4.7）；独立 verifier 结论 {{VERIFIER}}。', '全量镜像 e2e **163/163**；40 分钟稳定性未重跑（§4.7）；独立 verifier 结论 带条件 PASS（BLOCKER 0；开放 MAJOR 0；MINOR 2；OBS 12）。', 'zh 6.3 c')
# 7.1
z = rep(z, '| `upgrade/` | 3.2.0→3.2.1 真机升级日志、截图、升级前后版本与桌面快捷方式证据 |',
 '| `upgrade-final/` | 冻结 Setup（`f89a373d…`）的 3.2.0→3.2.1 真机升级证据（`probe.log`、`result.json` 17/17、`setup-install.log`、`data/`） |\n| `upgrade-pass1/`、`upgrade-pass2-provisional/` | 首轮失败（16/17，`desktop_lnk_args_gui`）与 provisional Setup 的 17/17 证据 |', 'zh 7.1 upgrade')
# 7.2
z = rep(z, '核对目录页提示、快捷方式与版本（`upgrade/`）。', '核对快捷方式、图标与版本（`upgrade-final/`）。', 'zh 7.2')
# 7.3
z = rep(z, '| `dist/DroidExtend-Setup-3.2.1.exe` | 待回填 | `{{SETUP_HASH}}` |', '| `dist/DroidExtend-Setup-3.2.1.exe` | 28,328,685 B | `' + SETUP_SHA + '` |', 'zh 7.3 setup')
z = rep(z, '| `dist/notes-3.2.1.release.md` | 待回填 | `{{NOTES_HASH}}` |', '| `dist/notes-3.2.1.release.md` | @@NOTES_SIZE@@ | `@@NOTES_SHA@@` |', 'zh 7.3 notes')
# 8
z = rep(z, '验证结论：最终 exe 上 exe 图标资源检查通过、非提权激活探针 ALL_OK（`WM_GETICON` 与 ICO 32/16 帧一致且 != 系统默认图标）、提权激活探针 17/17（0.019 s 退出、无 UAC、窗口恢复并前置）、`dx-shell` 单测 57 passed / 0 failed、`verify-version` PASS（3.2.1、versionCode 81、24 literals）；最终门禁 {{GATES_FINAL}}、最终 exe 图标/托盘探针 {{PROBE_FINAL}}、全量镜像 e2e {{E2E_FINAL}}、安装器真机升级 {{UPGRADE_TEST}}、独立 verifier {{VERIFIER}}；40 分钟稳定性按用户要求未重跑（§4.7）。',
 '验证结论：最终 exe 上 exe 图标资源检查通过、非提权激活探针 ALL_OK（`WM_GETICON` 与 ICO 32/16 帧一致且 != 系统默认图标）、提权激活探针 17/17（0.019 s 退出、无 UAC、窗口恢复并前置）、`dx-shell` 单测 57 passed / 0 failed、`verify-version` PASS（3.2.1、versionCode 81、24 literals）；最终门禁 通过（39 suites / 1465 passed / 0 failed / 4 ignored）、最终 exe 图标/托盘探针 复核完成（非提权探针 ALL_OK；托盘溢出弹窗首格为 D 图标）、全量镜像 e2e **163/163**、安装器真机升级 **17/17**（冻结 Setup，`UsePreviousTasks=no` 修复后）、独立 verifier 带条件 PASS（BLOCKER 0；开放 MAJOR 0；MINOR 2）；40 分钟稳定性按用户要求未重跑（§4.7）。', 'zh L315')
z = rep(z, '5. 发布：3.2.1 正式版发布事实见 §5.2（{{RELEASE_FACTS}}）。', '5. 发布：3.2.1 正式版发布事实见 §5.2（发布后回填）。', 'zh L317')
z = rep(z, '（`SelectDirReuse`、`desktopicon` 去 `checkedonce`，目录策略不变）', '（`SelectDirReuse`、`[Setup] UsePreviousTasks=no`、`desktopicon` 去 `checkedonce`，目录策略不变）', 'zh L314')
z = rep(z, '1. 3.2.1 完成用户 2026-12-20 反馈的三项修复：窗口/任务栏/托盘/托盘溢出/文件图标统一为 D 图标；隐藏到托盘后点快捷方式由非提权第二实例经命名事件唤醒已提权主实例并前置，不额外弹 UAC；安装器在复用旧目录时说明来源，并修复升级时桌面快捷方式不刷新。',
 '1. 3.2.1 完成用户 2026-12-20 反馈的三项修复：窗口/任务栏/托盘/托盘溢出/文件图标统一为 D 图标；隐藏到托盘后点快捷方式由非提权第二实例经命名事件唤醒已提权主实例并前置，不额外弹 UAC；安装器在复用旧目录时说明来源，并修复升级时桌面快捷方式不刷新（`[Setup] UsePreviousTasks=no` + `desktopicon` 去 `checkedonce`）。', 'zh L313')
save(ZH, z)
print('ZH remaining placeholders:', sorted(set(x for x in __import__('re').findall(r'\{\{[A-Z0-9_]+\}\}', z))))

# ---------------- EN REPORT ----------------
e = load(EN)
e = rep(e, 'final gates {{GATES_FINAL}}, final-exe icon/tray probes {{PROBE_FINAL}}, full mirror e2e {{E2E_FINAL}} (target 163/163), real-device installer upgrade 3.2.0→3.2.1 {{UPGRADE_TEST}}, independent verifier {{VERIFIER}}; 3.2.1 release facts are in §5.2.',
 'final gates passed (fmt / clippy / tests / verify-version / EN all green; 39 suites / 1465 passed / 0 failed / 4 ignored), final-exe icon/tray probes re-checked (non-elevated activation probe ALL_OK; tray overflow popup first cell shows the D icon), full mirror e2e **163/163**, real-device installer upgrade 3.2.0→3.2.1 **17/17** (frozen Setup silently overwrote in 2.91 s), independent verifier conditional PASS (BLOCKER 0; open MAJOR 0); 3.2.1 release facts are in §5.2.', 'en head')
e = rep(e, 'archive `dist/Stage15-Evidence-and-Release.zip` (`{{ZIP_HASH}}`; release facts in §5.2)', 'archive `dist/Stage15-Evidence-and-Release.zip` (hash and release facts in §5.2)', 'en L6')
e = rep(e, 'Done (final-exe tray overflow re-check {{PROBE_FINAL}})', 'Done (final-exe tray overflow popup first cell shows the D icon, see §4.3 C)', 'en DOD3')
e = rep(e, '**Explained** (real-device upgrade {{UPGRADE_TEST}}; the unknown directory awaits the user\'s exact path, see §6.2)', '**Explained** (real-device upgrade 17/17; the unknown directory awaits the user\'s exact path, see §6.2)', 'en row2b')
e = rep(e, '`desktopicon` drops `checkedonce`, so the desktop shortcut is ticked and refreshed by default on upgrade | Full-disk scan (20:30–20:38) confirmed 3.2.0 created no unknown directory and `D:\DroidExtend` has been reused since 2026-10-19; the stale desktop shortcut (2026-11-14, empty parameters) was traced to `checkedonce`; real-device upgrade 3.2.0→3.2.1 {{UPGRADE_TEST}} |',
 '`[Setup] UsePreviousTasks=no` (no inherited old task state) + `desktopicon` drops `checkedonce`, so the desktop shortcut is ticked and refreshed by default on upgrade | Full-disk scan (20:30–20:38) confirmed 3.2.0 created no unknown directory and `D:\DroidExtend` has been reused since 2026-10-19; the stale desktop shortcut (2026-11-14, empty parameters) was traced to `checkedonce` + `UsePreviousTasks=yes` inheriting the old task state; real-device upgrade 3.2.0→3.2.1 **17/17** (frozen Setup, see §4.5) |', 'en row2')
e = rep(e, '| 11 | `desktopicon` drops `checkedonce`; on upgrade the desktop shortcut is ticked by default and refreshed with the `gui` parameter | Done (real-device upgrade {{UPGRADE_TEST}}) | §3.6, §4.5 |',
 '| 11 | `[Setup] UsePreviousTasks=no` + `desktopicon` drops `checkedonce`; on upgrade the desktop shortcut is ticked by default and refreshed with the `gui` parameter | Done (real-device upgrade **17/17**, frozen Setup, see §4.5) | §3.6, §4.5 |', 'en DOD11')
e = rep(e, 'Done (exe and APK frozen, see §4.2, §7.3; Setup frozen after build at `{{SETUP_HASH}}`)', 'Done (exe, APK and Setup all frozen, see §4.2, §7.3)', 'en DOD12')
e = rep(e, '{{GATES_FINAL}} (`verify-version` recorded PASS: 3.2.1, versionCode 81, 24 literals)', 'passed (39 suites / 1465 passed / 0 failed / 4 ignored; fmt / clippy / tests / verify-version / EN all green; `verify-version` PASS: 3.2.1, versionCode 81, 24 literals)', 'en DOD13')
e = rep(e, '| 14 | Full mirror e2e | {{E2E_FINAL}} (target 163/163) | §4.6 |', '| 14 | Full mirror e2e | **163/163** (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; 2026-12-20 22:12:53–22:19:04, final exe `8789a59d…`) | §4.6 |', 'en DOD14')
e = rep(e, 'Done (notes `{{NOTES_HASH}}`; release facts and backfill in §5.2)', 'Done (notes hash and release facts in §5.2)', 'en DOD16')
e = rep(e, '| 17 | Real-device installer upgrade 3.2.0→3.2.1 (`D:\DroidExtend`) | {{UPGRADE_TEST}} | §4.5 |', '| 17 | Real-device installer upgrade 3.2.0→3.2.1 (`D:\DroidExtend`) | passed (17/17, frozen Setup; the first pass without `UsePreviousTasks=no` scored 16/17, 17/17 after the fix) | §4.5 |', 'en DOD17')
e = rep(e, '| 18 | Independent verifier review | {{VERIFIER}} | §4.8 |', '| 18 | Independent verifier review | conditional PASS (BLOCKER 0; open MAJOR 0; MINOR 2; OBS 12; NIT 0; see §4.8) | §4.8 |', 'en DOD18')
e = rep(e, '| 19 | Publish 3.2.1 (6 assets, stable) and CI | {{RELEASE_FACTS}} | §5.2 |', '| 19 | Publish 3.2.1 (6 assets, stable) and CI | release facts in §5.2 | §5.2 |', 'en DOD19')
e = rep(e, '| 20 | Post-release backfill (§5.2, report and ZIP hashes) | {{BACKFILL}} | §5.2 |', '| 20 | Post-release backfill (§5.2, report and ZIP hashes) | see §5.2 and `release/release-record.md` | §5.2 |', 'en DOD20')
e = rep(e, '`dist/DroidExtend-Setup-3.2.1.exe` (`{{SETUP_HASH}}`).', '`dist/DroidExtend-Setup-3.2.1.exe` (28,328,685 B, SHA-256 `' + SETUP_SHA + '`).', 'en L48')
e = rep(e, 'full gates {{GATES_FINAL}}.', 'full gates passed (39 suites / 1465 passed / 0 failed / 4 ignored; fmt / clippy / tests / verify-version / EN all green).', 'en L50')
e = rep(e, 'this report in Chinese and English, `dist/notes-3.2.1.release.md` (`{{NOTES_HASH}}`), ADR-017 (zh/en)', 'this report in Chinese and English, `dist/notes-3.2.1.release.md` (hash in §7.3), ADR-017 (zh/en)', 'en L51')
e = rep(e, 'and `dist/Stage15-Evidence-and-Release.zip` (`{{ZIP_HASH}}`).', 'and `dist/Stage15-Evidence-and-Release.zip` (hash and release facts in §5.2).', 'en L52')
# 3.6
e = rep(e, '### 3.6 Installer (`tools/installer/DroidExtend.iss`, 536 lines)', '### 3.6 Installer (`tools/installer/DroidExtend.iss`, 505 lines)', 'en 3.6 head')
e = rep(e, '`DisableDirPage=no`, `UsePreviousAppDir=yes` (lines 57–58);', '`DisableDirPage=no`, `UsePreviousAppDir=yes` (lines 57–58), `UsePreviousTasks=no` (line 66, no inherited old task state);', 'en 3.6 dir')
e = rep(e, '- **`[CustomMessages]` (lines 174–175)**', '- **`[CustomMessages]` (lines 181–183)**', 'en 3.6 custom')
e = rep(e, '- **`InitializeWizard` (lines 396–415)**', '- **`InitializeWizard` (lines 404–423)**', 'en 3.6 init')
e = rep(e, '- **`[Tasks]` (lines 178–182)**: `desktopicon` drops `checkedonce`, so on upgrade it is ticked by default and the desktop shortcut is refreshed (`{autodesktop}\DroidExtend.lnk`, `Parameters: "gui"`, `IconFilename: "{app}\DroidExtend.ico"`, line 244); the Start-menu entry (lines 236–237) already carried `gui`.',
 '- **`[Tasks]` and `[Setup] UsePreviousTasks=no` (lines 59–66, 186–190)**: `desktopicon` drops `checkedonce`; on its own that is not enough — Inno defaults to `UsePreviousTasks=yes`, which inherits the old registry `Deselected Tasks: desktopicon`, so `[Setup]` adds `UsePreviousTasks=no` (line 66). On upgrade the desktop shortcut is ticked and refreshed by default (`{autodesktop}\DroidExtend.lnk`, `Parameters: "gui"`, `IconFilename: "{app}\DroidExtend.ico"`, line 252; in the first pass with only `checkedonce` removed the desktop shortcut was still not refreshed and the real-device upgrade scored 16/17, see §4.5); the Start-menu entry (lines 244–245) already carried `gui`.', 'en 3.6 tasks')
e = rep(e, 'this report in Chinese and English, `dist/notes-3.2.1.release.md` (`{{NOTES_HASH}}`), ADR-017 (zh/en), devlog and CHANGELOG §81.', 'this report in Chinese and English, `dist/notes-3.2.1.release.md` (hash in §7.3), ADR-017 (zh/en), devlog and CHANGELOG §81.', 'en L146')
# 4.1
e = rep(e, '| `cargo fmt --all -- --check` | {{GATES_FINAL}} | `gates/fmt.log` |', '| `cargo fmt --all -- --check` | exit 0 (passed) | `gates/fmt.log` |', 'en fmt')
e = rep(e, '| `cargo clippy --offline --workspace --all-targets -- -D warnings` | {{GATES_FINAL}} | `gates/clippy.log` |', '| `cargo clippy --offline --workspace --all-targets -- -D warnings` | exit 0 (passed, 0 warnings) | `gates/clippy.log` |', 'en clippy')
e = rep(e, '| `cargo test --offline --workspace` | {{GATES_FINAL}} | `gates/tests.log` |', '| `cargo test --offline --workspace` | 39 suites / 1465 passed / 0 failed / 4 ignored (exit 0) | `gates/tests.log` |', 'en tests')
e = rep(e, '| `DX_SYSTEM_LANG=en cargo test --offline --workspace` | {{GATES_FINAL}} | `gates/tests-en.log` |', '| `DX_SYSTEM_LANG=en cargo test --offline --workspace` | 39 suites / 1465 passed / 0 failed / 4 ignored (exit 0) | `gates/tests-en.log` |', 'en tests-en')
e = rep(e, 'The full final-round figures {{GATES_FINAL}}, to be backfilled by the lead.', 'All five final-round checks (2026-12-20 22:11–22:12, `gates/summary.txt`) exited 0. The first `tests-en` round exposed a pre-existing test race (`dx-session/tests/server_loopback.rs` `new_connection_replaces_old_and_resets_client_state` counted handshake log lines without waiting); it now waits with `wait_until` (test code only, exe bytes unaffected).', 'en L160')
e = rep(e, '| `dist/DroidExtend-Setup-3.2.1.exe` | to be backfilled | `{{SETUP_HASH}}` | Inno Setup 6 build (embeds the finalised README and assets), frozen before publication |',
 '| `dist/DroidExtend-Setup-3.2.1.exe` | 28,328,685 B | `' + SETUP_SHA + '` | Built 2026-12-20 22:34 (`build_setup_final.log`); embeds the README and assets finalised after 22:32, frozen before publication |', 'en 4.2 setup')
e = rep(e, '| `dist/notes-3.2.1.release.md` | to be backfilled | `{{NOTES_HASH}}` | Release body (Chinese and English merged; checksum table appended by `release`) |',
 '| `dist/notes-3.2.1.release.md` | @@NOTES_SIZE@@ | `@@NOTES_SHA@@` | Release body (Chinese and English merged; checksum table appended by `release`) |', 'en 4.2 notes')
e = rep(e, 'with the final-exe re-check {{PROBE_FINAL}}.', 'with the final-exe re-check done: the `probe_tray2.py` run (22:04, pid 33224) opened the 「显示隐藏的图标」 (Show hidden icons) overflow popup and its first cell shows the D icon (`tray2/02-overflow-open.png`, `crop-overflow.png`); the non-elevated activation probe was also re-run ALL_OK on the final exe (`probe/`).', 'en 4.3C')
e = section(e, '### 4.5 Real-device installer upgrade (3.2.0 → 3.2.1)', '\n### 4.6 Full mirror e2e',
'''### 4.5 Real-device installer upgrade (3.2.0 → 3.2.1)

- **Plan**: run `dist/DroidExtend-Setup-3.2.1.exe` over the existing 3.2.0 install at `D:\DroidExtend`; check: `/SILENT` without `/DIR` reuses `D:\DroidExtend` and creates no new directory; the `SelectDirReuse` note is set by `InitializeWizard` when reusing the old folder (wording in §3.6; `/SILENT` shows no wizard pages); the desktop shortcut is refreshed with the `gui` parameter; after the upgrade `--version` is 3.2.1, the exe has an icon resource and launches/exits cleanly.
- **First pass (provisional Setup, 22:21, 28,323,696 B `426b1007…`)**: **16/17**, the only failure being `desktop_lnk_args_gui` — the public desktop shortcut parameters were still empty. Root cause: Inno defaults to `UsePreviousTasks=yes`, inheriting `Deselected Tasks: desktopicon` from 3.2.0's registry entry, so removing `checkedonce` alone was not enough. Fix: add `UsePreviousTasks=no` to the ISS `[Setup]` (evidence `upgrade-pass1/`).
- **Second pass (provisional Setup, 22:24, 28,323,701 B `3b535b6e…`)**: **17/17** (evidence `upgrade-pass2-provisional/`).
- **Final pass (frozen Setup, 22:34, 28,328,685 B `f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32`)**: first restored `D:\DroidExtend` to 3.2.0 with `dist/DroidExtend-Setup-3.2.0.exe` silently and reset the public desktop shortcut to the 3.2.0-era empty parameters (a non-admin process cannot write the public desktop, so this was done elevated through `WScript.Shell` and read back as `args=''`); then ran the frozen final Setup silently through the elevation service (no `/DIR`): **17/17** (`result.json` `all_ok=true`, evidence `upgrade-final/`) — Setup exit code 0 (2.91 s); `D:\DroidExtend\DroidExtend.exe` changed from 3.2.0 `d8b829f3…` (`icon_count=0`) to 3.2.1 `8789a59d…` (`icon_count=1`); the install folder stayed `D:\DroidExtend` (`d_root` has only `D:\DroidExtend`, no new folder under `AppData\Local\Programs`); registry `DisplayVersion` 3.2.0→3.2.1; the public desktop shortcut `Parameters` changed from empty to `gui` with the correct target/icon; the main Start-menu shortcut has `gui`; the Setup log shows `DestDir=D:\DroidExtend`; the upgraded 3.2.1 launched and exited cleanly in 9.16 s (`--version` 3.2.1). The user machine's `D:\DroidExtend` is now 3.2.1.
- **Boundary**: the interactive installer wizard was not exercised in this round (the `SelectDirReuse` note was verified by the verifier with an identically structured `probe.iss` GUI experiment on Inno 6.7.3, see verifier OBS-1); the silent upgrade path is covered by the 17/17 run.
''', 'en 4.5')
e = rep(e, '{{E2E_FINAL}} (target 163/163; evidence `e2e/`).', '**163/163**: mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; 2026-12-20 22:12:53–22:19:04, final exe `8789a59d…` (`summary.json`); evidence `e2e/`.', 'en 4.6')
e = rep(e, '{{VERIFIER}}; the full report is `docs/evidence/stage15/verifier-report.md`.', '**conditional PASS**: BLOCKER 0; open MAJOR 0; MINOR 2 (the `UsePreviousTasks=no` side effect and the `SelectDirReuse` note not updating after browsing, both recorded in §6.2 and non-blocking); OBS 12; NIT 0. The full report is `docs/evidence/stage15/verifier-report.md`.', 'en 4.8')
e = rep(e, 'the checksum table is appended by `release`; `{{NOTES_HASH}}`).', 'the checksum table is appended by `release`; size and SHA-256 in §7.3).', 'en 5.1 notes')
e = section(e, '### 5.2 Release facts (backfilled after publication)', '\n## 6 Remaining Items and Boundaries',
'''### 5.2 Release facts (backfilled after publication)

- **Release**: to be backfilled after publication (release id, publication time, tag, release commit, URL, body length).
- **6 assets** (API size / sha256 match the local files one by one): `DroidExtend-Setup-3.2.1.exe` (28,328,685 B `f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32`); `DroidExtend.apk` 157,987 B `cc5756684c433009cc57429a97f1c9072e6d594ce3646cefc7733d6b52ccc45d`; `dx-app-3.2.1.exe` 5,522,944 B `8789a59d3da8eb8241907a6133ac83aa51660f146a91d310ee5b556520a3c407`; `Stage15-AcceptanceReport-zh.md`, `Stage15-AcceptanceReport-en.md` (report hashes to be backfilled after publication; the `dist/` snapshots are not rewritten); `Stage15-Evidence-and-Release.zip` (hash to be backfilled after publication).
- **CI**: to be backfilled after publication (run verdicts for the release commit and any fix commit).
- **Backfill commit and doc links**: to be backfilled after publication; release records, GitHub API snapshots and CI logs are in `docs/evidence/stage15/release/` (post-release additions, not in the ZIP).
- **Backfill scope**: this section, the header status and §1.2/§4.5/§4.6/§4.8/§6/§7/§8, `docs/evidence/stage15/release/`, README / README.en, ADR-017 (zh/en), devlog / CHANGELOG §81; the published `dist/Stage15-*` snapshots and the ZIP are not rewritten.
''', 'en 5.2')
e = rep(e, 'the installer shows the `SelectDirReuse` note when reusing an old directory; `desktopicon` drops `checkedonce`;', 'the installer shows the `SelectDirReuse` note when reusing an old directory; `[Setup] UsePreviousTasks=no` + `desktopicon` drops `checkedonce`;', 'en 6.1')
e = rep(e, '- **When the `SelectDirReuse` note appears**: only when the reused directory equals `PreviousInstallDir()`; it does not appear when `/DIR=` points elsewhere or the user clicks 「浏览」 (Browse).',
 '- **When the `SelectDirReuse` note appears**: only when the reused directory equals `PreviousInstallDir()`; it does not appear when `/DIR=` points elsewhere or the user clicks 「浏览」 (Browse). The note is set once in `InitializeWizard`, so after clicking Browse to pick another folder the text does not update (cosmetic only; recorded as a 3.2.2 candidate, verifier MINOR-2).', 'en 6.2 selectdir')
e = rep(e, '- **The desktop shortcut is ticked by default on upgrade**: after dropping `checkedonce` it is ticked and refreshed on upgrade; if the user clears it manually it is not refreshed (normal Inno behaviour).',
 '- **The desktop shortcut is ticked by default on upgrade**: `UsePreviousTasks=no` does not inherit the old task state, and after dropping `checkedonce` it is ticked and refreshed on upgrade; if the user clears it manually it is not refreshed (normal Inno behaviour). Side effect: a user who deliberately unticked the desktop shortcut earlier will see it re-ticked and recreated on upgrade (verifier MINOR-1; it can be unticked again in the wizard).', 'en 6.2 shortcut')
e = rep(e, 'with the final-exe re-check {{PROBE_FINAL}}.', 'with the final-exe re-check done (non-elevated activation probe ALL_OK; tray overflow popup first cell shows the D icon, see §4.3 C).', 'en 6.3 a')
e = rep(e, '- The real-device upgrade ran only on the user machine\'s `D:\DroidExtend` ({{UPGRADE_TEST}}); a clean install, silent install, uninstall and rollback were not covered.', '- The real-device upgrade ran only on the user machine\'s `D:\DroidExtend` with `/SILENT` (17/17, frozen Setup, see §4.5); a clean install, interactive wizard and uninstall/rollback were not covered.', 'en 6.3 b')
e = rep(e, '- Full mirror e2e {{E2E_FINAL}}; the 40-minute stability run was not repeated (§4.7); independent verifier verdict {{VERIFIER}}.', '- Full mirror e2e **163/163**; the 40-minute stability run was not repeated (§4.7); independent verifier verdict: conditional PASS (BLOCKER 0; open MAJOR 0; MINOR 2; OBS 12).', 'en 6.3 c')
e = rep(e, '| `upgrade/` | 3.2.0→3.2.1 real-device upgrade log, screenshots, before/after version and desktop-shortcut evidence |',
 '| `upgrade-final/` | Real-device 3.2.0→3.2.1 upgrade evidence with the frozen Setup (`f89a373d…`): `probe.log`, `result.json` 17/17, `setup-install.log`, `data/` |\n| `upgrade-pass1/`, `upgrade-pass2-provisional/` | First-pass failure (16/17, `desktop_lnk_args_gui`) and the provisional-Setup 17/17 evidence |', 'en 7.1 upgrade')
e = rep(e, 'check the directory-page note, shortcuts and version (`upgrade/`).', 'check the shortcut, icon and version (`upgrade-final/`).', 'en 7.2')
e = rep(e, '| `dist/DroidExtend-Setup-3.2.1.exe` | to be backfilled | `{{SETUP_HASH}}` |', '| `dist/DroidExtend-Setup-3.2.1.exe` | 28,328,685 B | `' + SETUP_SHA + '` |', 'en 7.3 setup')
e = rep(e, '| `dist/notes-3.2.1.release.md` | to be backfilled | `{{NOTES_HASH}}` |', '| `dist/notes-3.2.1.release.md` | @@NOTES_SIZE@@ | `@@NOTES_SHA@@` |', 'en 7.3 notes')
e = rep(e, 'Verification: on the final exe the exe icon resource check passed, the non-elevated activation probe is ALL_OK (`WM_GETICON` matches the ICO 32/16 frames and differs from the system default icon), the elevated activation probe is 17/17 (0.019 s exit, no UAC, window restored and foreground), `dx-shell` unit tests 57 passed / 0 failed, `verify-version` PASS (3.2.1, versionCode 81, 24 literals); final gates {{GATES_FINAL}}, final-exe icon/tray probes {{PROBE_FINAL}}, full mirror e2e {{E2E_FINAL}}, real-device installer upgrade {{UPGRADE_TEST}}, independent verifier {{VERIFIER}}; the 40-minute stability run was not repeated at the user\'s request (§4.7).',
 'Verification: on the final exe the exe icon resource check passed, the non-elevated activation probe is ALL_OK (`WM_GETICON` matches the ICO 32/16 frames and differs from the system default icon), the elevated activation probe is 17/17 (0.019 s exit, no UAC, window restored and foreground), `dx-shell` unit tests 57 passed / 0 failed, `verify-version` PASS (3.2.1, versionCode 81, 24 literals); final gates passed (39 suites / 1465 passed / 0 failed / 4 ignored), final-exe icon/tray probes re-checked (non-elevated probe ALL_OK; tray overflow popup first cell shows the D icon), full mirror e2e **163/163**, real-device installer upgrade **17/17** (frozen Setup, after the `UsePreviousTasks=no` fix), independent verifier conditional PASS (BLOCKER 0; open MAJOR 0; MINOR 2); the 40-minute stability run was not repeated at the user\'s request (§4.7).', 'en L315')
e = rep(e, '5. Publishing: the 3.2.1 stable release facts are in §5.2 ({{RELEASE_FACTS}}).', '5. Publishing: the 3.2.1 stable release facts are in §5.2 (backfilled after publication).', 'en L317')
e = rep(e, '`DroidExtend.iss` (`SelectDirReuse`, `desktopicon` without `checkedonce`, directory policy unchanged)', '`DroidExtend.iss` (`SelectDirReuse`, `[Setup] UsePreviousTasks=no`, `desktopicon` without `checkedonce`, directory policy unchanged)', 'en L314')
e = rep(e, '1. 3.2.1 fixes the three issues reported by the user on 2026-12-20: window/taskbar/tray/tray overflow/file icons all use the D icon; clicking the shortcut after hiding to the tray has the non-elevated second instance wake and foreground the elevated primary through the named event with no extra UAC; the installer explains the source of a reused directory and fixes the stale desktop shortcut on upgrade.',
 '1. 3.2.1 fixes the three issues reported by the user on 2026-12-20: window/taskbar/tray/tray overflow/file icons all use the D icon; clicking the shortcut after hiding to the tray has the non-elevated second instance wake and foreground the elevated primary through the named event with no extra UAC; the installer explains the source of a reused directory and fixes the stale desktop shortcut on upgrade (`[Setup] UsePreviousTasks=no` + `desktopicon` without `checkedonce`).', 'en L313')
save(EN, e)
print('EN remaining placeholders:', sorted(set(x for x in __import__('re').findall(r'\{\{[A-Z0-9_]+\}\}', e))))

# ---------------- NOTES ----------------
n = load(NOTES)
n = rep(n, '非提权探针与最终 exe 上的托盘溢出复核 {{PROBE_FINAL}}。', '最终 exe 复核完成（非提权激活探针 ALL_OK：`WM_GETICON` 小/大图标 RGBA 与 ICO 16/32 帧一致且 != 系统默认图标，第二实例 0.02 s 退出 0；托盘溢出弹窗首格为 D 图标）。', 'notes PROBE zh')
n = rep(n, 'the non-elevated probe and tray overflow re-check on the final exe {{PROBE_FINAL}}.', 'the final-exe re-check is done (non-elevated activation probe ALL_OK: `WM_GETICON` small/big RGBA match the ICO 16/32 frames and differ from the system default icon, second instance exits 0 in 0.02 s; tray overflow popup first cell shows the D icon).', 'notes PROBE en')
n = rep(n, '（`D:\DroidExtend` 3.2.0 → 3.2.1；验证复用目录提示、桌面快捷方式刷新带 `gui`、图标与 3.2.1 启动）：{{UPGRADE_TEST}}。',
 '（`D:\DroidExtend` 3.2.0 → 3.2.1；验证沿用目录、桌面快捷方式刷新带 `gui`、图标与 3.2.1 启动）：**17/17 通过**。用发布前冻结的最终 Setup（28,328,685 B / SHA256 `' + SETUP_SHA + '`）在还原为 3.2.0 的 `D:\DroidExtend` 上静默覆盖升级（`/SILENT` 不带 `/DIR`，2.91 s，退出码 0）：沿用 `D:\DroidExtend`、未新建目录；桌面快捷方式参数由空刷新为 `gui`；exe 图标资源 0→1；注册表 `DisplayVersion=3.2.1`；升级后 3.2.1 启动 9.16 s 干净退出。首轮仅去掉 `checkedonce` 未加 `UsePreviousTasks=no` 时桌面快捷方式未刷新（16/17），修复后 17/17。', 'notes UPGRADE zh')
n = rep(n, '(`D:\DroidExtend` 3.2.0 → 3.2.1; verifying the reused-directory note, desktop shortcut refresh with `gui`, the icon and 3.2.1 launch): {{UPGRADE_TEST}}.',
 '(`D:\DroidExtend` 3.2.0 → 3.2.1; verifying the reused folder, desktop shortcut refresh with `gui`, the icon and 3.2.1 launch): **passed 17/17**. The frozen final Setup (28,328,685 B / SHA256 `' + SETUP_SHA + '`) silently overwrote a restored 3.2.0 `D:\DroidExtend` (`/SILENT` without `/DIR`, 2.91 s, exit code 0): `D:\DroidExtend` was reused and no new directory was created; the desktop shortcut parameters changed from empty to `gui`; the exe icon resource went 0→1; registry `DisplayVersion=3.2.1`; the upgraded 3.2.1 launched and exited cleanly in 9.16 s. The first pass without `UsePreviousTasks=no` did not refresh the desktop shortcut (16/17); after the fix it passed 17/17.', 'notes UPGRADE en')
n = rep(n, '- **全量镜像 e2e**：{{E2E_FINAL}}；**最终门禁**（fmt / clippy / tests / verify-version / EN 文档）：{{GATES_FINAL}}；`dx-shell` 单测 **57 passed / 0 failed**（含 icon 4 个、single 6 个）。',
 '- **全量镜像 e2e**：**163/163**（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22；2026-12-20 22:12:53–22:19:04，最终 exe `8789a59d…`）；**最终门禁**（fmt / clippy / tests / verify-version / EN）：**全绿**（39 suites / 1465 passed / 0 failed / 4 ignored，exit 0）；`dx-shell` 单测 **57 passed / 0 failed**（含 icon 4 个、single 6 个）。', 'notes E2E zh')
n = rep(n, '- **Full mirror e2e**: {{E2E_FINAL}}; **final gates** (fmt / clippy / tests / verify-version / EN docs): {{GATES_FINAL}}; `dx-shell` unit tests **57 passed / 0 failed** (including 4 icon tests and 6 single-instance tests).',
 '- **Full mirror e2e**: **163/163** (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; 2026-12-20 22:12:53–22:19:04, final exe `8789a59d…`); **final gates** (fmt / clippy / tests / verify-version / EN): **all green** (39 suites / 1465 passed / 0 failed / 4 ignored, exit 0); `dx-shell` unit tests **57 passed / 0 failed** (including 4 icon tests and 6 single-instance tests).', 'notes E2E en')
save(NOTES, n)
print('NOTES remaining placeholders:', sorted(set(x for x in __import__('re').findall(r'\{\{[A-Z0-9_]+\}\}', n))))
print('MISSES:', misses)
