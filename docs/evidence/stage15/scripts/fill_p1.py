# -*- coding: utf-8 -*-
import io, os, re, sys
sys.stdout = io.TextIOWrapper(sys.stdout.buffer, encoding='utf-8')
ROOT = r'D:\dsh projects\droid-extend'
def rd(f): return open(os.path.join(ROOT, f), encoding='utf-8').read()
def wr(f, t): open(os.path.join(ROOT, f), 'w', encoding='utf-8', newline='\n').write(t)
miss = []
def rep(t, old, new, tag):
    if old not in t:
        miss.append(tag)
        return t
    return t.replace(old, new)
def repall(f, pairs):
    t = rd(f)
    for i, (o, n) in enumerate(pairs):
        t = rep(t, o, n, f + '#' + str(i) + ':' + o[:40])
    wr(f, t)

# ---------------- values ----------------
GATES_ZH = '39 suites / 1465 passed / 0 failed / 4 ignored；fmt / clippy / tests / verify-version / EN 全绿'
GATES_EN = '39 suites / 1465 passed / 0 failed / 4 ignored; fmt / clippy / tests / verify-version / EN all green'
E2E_ZH = '**163/163**（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22；2026-12-20 22:12:53–22:19:04，最终 exe `8789a59d…`）'
E2E_EN = '**163/163** (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; 2026-12-20 22:12:53–22:19:04, final exe `8789a59d…`)'
PROBE_ZH = '完成（非提权激活探针 ALL_OK：`WM_GETICON` 小/大图标 RGBA 与 ICO 16/32 帧一致且不等于系统默认图标，第二实例 0.02 s 退出 0，窗口恢复并前置；提权激活探针 17/17；托盘溢出弹窗首格为 D 图标；均为最终 exe `8789a59d…`）'
PROBE_EN = 'Done (non-elevated activation probe ALL_OK: `WM_GETICON` small/large RGBA match the ICO 16/32 frames and differ from the system default; second instance exits 0 in 0.02 s; window restored and foregrounded; elevated activation probe 17/17; tray overflow popup first cell shows the D icon; all on the final exe `8789a59d…`)'
PROBE_ACT_ZH = 'ALL_OK（`WM_GETICON` 小/大图标 RGBA 与 ICO 16/32 帧一致且不等于系统默认图标；第二实例 0.02 s 退出 0；窗口恢复并前置；最终 exe `8789a59d…`）'
PROBE_ACT_EN = 'ALL_OK (`WM_GETICON` small/large RGBA match the ICO 16/32 frames and differ from the system default; second instance exits 0 in 0.02 s; window restored and foregrounded; final exe `8789a59d…`)'
TRAY_ZH = '托盘溢出弹窗首格为 D 图标（最终 exe `8789a59d…` 复核，截图 `tray2/crop-overflow.png`）'
TRAY_EN = 'tray overflow popup first cell shows the D icon (re-checked on the final exe `8789a59d…`, screenshot `tray2/crop-overflow.png`)'
UPG_ZH = '真机升级通过（17/17；首轮未加 `UsePreviousTasks=no` 时 16/17、修复后 17/17）：3.2.0 → 3.2.1 覆盖升级，`/SILENT` 未带 `/DIR` 沿用 `D:\DroidExtend`、未新建目录，桌面快捷方式参数由空刷新为 `gui`，exe 图标资源 0→1，升级后 3.2.1 启动并干净退出'
UPG_EN = 'real-device upgrade passed (17/17; the first pass without `UsePreviousTasks=no` scored 16/17, 17/17 after the fix): in-place 3.2.0 → 3.2.1 upgrade, `/SILENT` without `/DIR` reused `D:\DroidExtend` and created no new directory, the desktop shortcut parameters changed from empty to `gui`, the exe icon resource count went 0→1, and the upgraded 3.2.1 launched and exited cleanly'
REL_URL = 'https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.1'
REL_FACTS_ZH = '2026-12-20 发布；发布记录见验收报告 §5.2'
REL_FACTS_EN = 'published 2026-12-20; release record in acceptance report §5.2'

# ---------------- README.md ----------------
repall('README.md', [
 ('并去掉桌面快捷方式任务的 `checkedonce`，升级时默认勾选并刷新桌面快捷方式（带 `gui` 参数）。', '、去掉桌面快捷方式任务的 `checkedonce` 并设 `[Setup] UsePreviousTasks=no`（不继承旧版取消勾选状态；否则 3.2.0 的 `Deselected Tasks: desktopicon` 会让升级后桌面快捷方式仍不刷新），升级时默认勾选并刷新桌面快捷方式（带 `gui` 参数）。'),
 ('3.2.1 起桌面快捷方式任务去掉 `checkedonce`，升级时默认勾选并刷新（带 `gui` 参数）；', '3.2.1 起桌面快捷方式任务去掉 `checkedonce` 并设 `[Setup] UsePreviousTasks=no`（不继承旧版取消勾选状态；否则 3.2.0 的 `Deselected Tasks: desktopicon` 会让升级后桌面快捷方式仍不刷新），升级时默认勾选并刷新（带 `gui` 参数）；'),
 ('升级时桌面快捷方式任务默认勾选并刷新（带 `gui` 参数）；', '升级时桌面快捷方式任务默认勾选并刷新（带 `gui` 参数；`[Setup] UsePreviousTasks=no` 不继承旧版取消勾选状态，`desktopicon` 去掉 `checkedonce`）；'),
 ('{{PROBE_ACTIVATE_FINAL}}', PROBE_ACT_ZH),
 ('{{TRAY_FINAL}}', TRAY_ZH),
 ('{{INSTALLER_UPGRADE_FINAL}}', UPG_ZH),
 ('{{E2E_FINAL}}', E2E_ZH),
 ('{{GATES_FINAL}}', GATES_ZH),
 ('{{STAGE15_REPORT_ZH}}', 'docs/阶段15-图标托盘激活与安装目录修复.md'),
 ('{{STAGE15_REPORT_EN}}', 'docs/STAGE15_ICONS_TRAY_ACTIVATION_INSTALLER.en.md'),
 ('{{RELEASE_URL}}', REL_URL),
 ('{{RELEASE_FACTS}}', REL_FACTS_ZH),
])

# ---------------- README.en.md ----------------
repall('README.en.md', [
 ('and drops `checkedonce` from the desktop-icon task so an upgrade ticks it by default and refreshes the desktop shortcut (with the `gui` argument).', 'and drops `checkedonce` from the desktop-icon task, also setting `[Setup] UsePreviousTasks=no` (so the old unticked task state is not inherited), so an upgrade ticks it by default and refreshes the desktop shortcut (with the `gui` argument).'),
 ('and the desktop-shortcut task no longer uses `checkedonce`, so an upgrade ticks it by default and refreshes the shortcut with the `gui` argument', 'and the desktop-shortcut task no longer uses `checkedonce` and `[Setup] UsePreviousTasks=no` prevents inheriting an old unticked task state, so an upgrade ticks it by default and refreshes the shortcut with the `gui` argument'),
 ('Since 3.2.1 the desktop-shortcut task no longer uses `checkedonce`, so an upgrade ticks it by default and refreshes the desktop shortcut (with the `gui` argument);', 'Since 3.2.1 the desktop-shortcut task no longer uses `checkedonce` and `[Setup] UsePreviousTasks=no` prevents inheriting an old unticked state, so an upgrade ticks it by default and refreshes the desktop shortcut (with the `gui` argument);'),
 ('the desktop-shortcut task is ticked by default on upgrade and refreshes the shortcut with the `gui` argument;', 'the desktop-shortcut task is ticked by default on upgrade and refreshes the shortcut with the `gui` argument (`[Setup] UsePreviousTasks=no` stops the old unticked state being inherited, and `desktopicon` drops `checkedonce`);'),
 ('{{PROBE_ACTIVATE_FINAL}}', PROBE_ACT_EN),
 ('{{TRAY_FINAL}}', TRAY_EN),
 ('{{INSTALLER_UPGRADE_FINAL}}', UPG_EN),
 ('{{E2E_FINAL}}', E2E_EN),
 ('{{GATES_FINAL}}', GATES_EN),
 ('{{STAGE15_REPORT_ZH}}', 'docs/阶段15-图标托盘激活与安装目录修复.md'),
 ('{{STAGE15_REPORT_EN}}', 'docs/STAGE15_ICONS_TRAY_ACTIVATION_INSTALLER.en.md'),
 ('{{RELEASE_URL}}', REL_URL),
 ('{{RELEASE_FACTS}}', REL_FACTS_EN),
])

# ---------------- rust/README.md ----------------
repall('rust/README.md', [
 ('桌面快捷方式任务去掉 `checkedonce`，升级时默认勾选并刷新（带 `gui` 参数）；', '桌面快捷方式任务去掉 `checkedonce` 并设 `[Setup] UsePreviousTasks=no`（不继承旧版取消勾选状态），升级时默认勾选并刷新（带 `gui` 参数）；'),
 ('全量套件数与通过数见 {{GATES_FINAL}}', '全量套件数与通过数见验收报告 §4.1（本次最终门禁 39 suites / 1465 passed / 0 failed / 4 ignored）'),
 ('{{PROBE_ACTIVATE_FINAL}}', PROBE_ACT_ZH),
 ('{{TRAY_FINAL}}', TRAY_ZH),
 ('{{INSTALLER_UPGRADE_FINAL}}', UPG_ZH),
 ('{{E2E_FINAL}}', E2E_ZH),
 ('{{GATES_FINAL}}', GATES_ZH),
 ('Setup（`dist/DroidExtend-Setup-3.2.1.exe`）与发布事实见验收报告（{{RELEASE_FACTS}}）', 'Setup（`dist/DroidExtend-Setup-3.2.1.exe`，哈希见验收报告 §4.2）与发布事实见验收报告（2026-12-20 发布，发布记录见 §5.2）'),
 ('{{STAGE15_REPORT_ZH}}', '../docs/阶段15-图标托盘激活与安装目录修复.md'),
 ('{{STAGE15_REPORT_EN}}', '../docs/STAGE15_ICONS_TRAY_ACTIVATION_INSTALLER.en.md'),
 ('与 {{RELEASE_URL}}（{{RELEASE_FACTS}}）', '与 [v3.2.1 发布页](' + REL_URL + ')（2026-12-20 发布，发布记录见验收报告 §5.2）'),
 ('{{RELEASE_URL}}', REL_URL),
 ('{{RELEASE_FACTS}}', REL_FACTS_ZH),
])

# ---------------- rust/README.en.md ----------------
repall('rust/README.en.md', [
 ('and drops `checkedonce` from the desktop-icon task so an upgrade ticks it by default and refreshes the desktop shortcut (with the `gui` argument);', 'drops `checkedonce` from the desktop-icon task and sets `[Setup] UsePreviousTasks=no` (so an old unticked state is not inherited), so an upgrade ticks it by default and refreshes the desktop shortcut (with the `gui` argument);'),
 ('see {{GATES_FINAL}} for the full suite and pass counts', 'see the acceptance report §4.1 for the full suite and pass counts (final gates: 39 suites / 1465 passed / 0 failed / 4 ignored)'),
 ('{{PROBE_ACTIVATE_FINAL}}', PROBE_ACT_EN),
 ('{{TRAY_FINAL}}', TRAY_EN),
 ('{{INSTALLER_UPGRADE_FINAL}}', UPG_EN),
 ('{{E2E_FINAL}}', E2E_EN),
 ('{{GATES_FINAL}}', GATES_EN),
 ('Setup (`dist/DroidExtend-Setup-3.2.1.exe`) and release facts are in the acceptance report ({{RELEASE_FACTS}})', 'Setup (`dist/DroidExtend-Setup-3.2.1.exe`, hash in acceptance report §4.2) and release facts are in the acceptance report (published 2026-12-20; release record in §5.2)'),
 ('{{STAGE15_REPORT_ZH}}', '../docs/阶段15-图标托盘激活与安装目录修复.md'),
 ('{{STAGE15_REPORT_EN}}', '../docs/STAGE15_ICONS_TRAY_ACTIVATION_INSTALLER.en.md'),
 ('and {{RELEASE_URL}} ({{RELEASE_FACTS}})', 'and the [v3.2.1 release page](' + REL_URL + ') (published 2026-12-20; release record in acceptance report §5.2)'),
 ('{{RELEASE_URL}}', REL_URL),
 ('{{RELEASE_FACTS}}', REL_FACTS_EN),
])

# ---------------- ADR.md ----------------
repall('docs/ADR.md', [
 ('关联问题：`[Tasks] desktopicon` 带 `checkedonce`，升级时任务被取消勾选（注册表 `Deselected Tasks: desktopicon`），2026-11-14 的旧公共桌面快捷方式（参数为空）没有刷新，导致桌面快捷方式过期。', '关联问题：`[Tasks] desktopicon` 带 `checkedonce` 且 Inno 默认 `UsePreviousTasks=yes`，升级时任务被取消勾选（注册表 `Deselected Tasks: desktopicon`），2026-11-14 的旧公共桌面快捷方式（参数为空）没有刷新，导致桌面快捷方式过期（真机首轮升级 16/17 即因此失败，补 `UsePreviousTasks=no` 后 17/17）。'),
 ('`[Tasks] desktopicon` 去掉 `checkedonce`，升级时默认勾选并刷新桌面快捷方式', '`[Setup]` 设 `UsePreviousTasks=no`（不继承旧版任务选择状态）且 `[Tasks] desktopicon` 去掉 `checkedonce`，升级时默认勾选并刷新桌面快捷方式'),
 ('非提权探针与最终 exe 上的托盘溢出复核 {{PROBE_FINAL}}；安装器真机升级（`D:\DroidExtend` 3.2.0 → 3.2.1）{{UPGRADE_TEST}}；最终门禁 {{GATES_FINAL}}；全量镜像 e2e {{E2E_FINAL}}；', '非提权探针与最终 exe 上的托盘溢出复核 ' + PROBE_ZH + '；安装器真机升级（`D:\DroidExtend` 3.2.0 → 3.2.1）' + UPG_ZH + '；最终门禁 ' + GATES_ZH + '；全量镜像 e2e ' + E2E_ZH + '；'),
])

# ---------------- ADR.en.md ----------------
repall('docs/ADR.en.md', [
 ('Related issue: `[Tasks] desktopicon` carried `checkedonce`, so on upgrade the task was unchecked (registry `Deselected Tasks: desktopicon`) and the stale public desktop shortcut (2026-11-14, no parameters) was not refreshed.', 'Related issue: `[Tasks] desktopicon` carried `checkedonce` and Inno defaults to `UsePreviousTasks=yes`, so on upgrade the task was unchecked (registry `Deselected Tasks: desktopicon`) and the stale public desktop shortcut (2026-11-14, no parameters) was not refreshed (the first real-device upgrade pass failed 16/17 for exactly this reason; adding `UsePreviousTasks=no` brought it to 17/17).'),
 ('`[Tasks] desktopicon` drops `checkedonce` so upgrades keep it checked by default and refresh the desktop shortcut', '`[Setup]` sets `UsePreviousTasks=no` (so an old unticked task state is not inherited) and `[Tasks] desktopicon` drops `checkedonce`, so upgrades keep it checked by default and refresh the desktop shortcut'),
 ('the non-elevated probe and tray overflow re-check on the final exe {{PROBE_FINAL}}; the real installer upgrade (`D:\DroidExtend` 3.2.0 → 3.2.1) {{UPGRADE_TEST}}; final gates {{GATES_FINAL}}; full mirror e2e {{E2E_FINAL}};', 'the non-elevated probe and tray overflow re-check on the final exe: ' + PROBE_EN + '; the real installer upgrade (`D:\DroidExtend` 3.2.0 → 3.2.1): ' + UPG_EN + '; final gates: ' + GATES_EN + '; full mirror e2e: ' + E2E_EN + ';'),
])

# ---------------- 开发日志.md ----------------
repall('开发日志.md', [
 ('关联问题：`[Tasks] desktopicon` 原来带 `checkedonce`，升级时任务被取消勾选（注册表 `Deselected Tasks: desktopicon`），2026-11-14 的旧公共桌面快捷方式（参数为空）没有刷新，导致桌面快捷方式过期。', '关联问题：`[Tasks] desktopicon` 原来带 `checkedonce` 且 Inno 默认 `UsePreviousTasks=yes`，升级时任务被取消勾选（注册表 `Deselected Tasks: desktopicon`），2026-11-14 的旧公共桌面快捷方式（参数为空）没有刷新，导致桌面快捷方式过期（真机首轮升级 16/17，补 `UsePreviousTasks=no` 后 17/17）。'),
 ('`[Tasks] desktopicon` 去掉 `checkedonce`，升级时默认勾选并刷新桌面快捷方式', '`[Setup]` 设 `UsePreviousTasks=no`（不继承旧版任务选择状态）且 `[Tasks] desktopicon` 去掉 `checkedonce`，升级时默认勾选并刷新桌面快捷方式'),
 ('非提权探针与最终 exe 上的托盘溢出复核 {{PROBE_FINAL}}。', '非提权探针与最终 exe 上的托盘溢出复核：' + PROBE_ZH + '。'),
 ('{{UPGRADE_TEST}}', UPG_ZH),
 ('{{GATES_FINAL}}', GATES_ZH),
 ('{{E2E_FINAL}}', E2E_ZH),
])

# ---------------- CHANGELOG.en.md ----------------
repall('CHANGELOG.en.md', [
 ('Related issue: `[Tasks] desktopicon` carried `checkedonce`, so on upgrade the task was unchecked (registry `Deselected Tasks: desktopicon`) and the stale public desktop shortcut (2026-11-14, no parameters) was not refreshed.', 'Related issue: `[Tasks] desktopicon` carried `checkedonce` and Inno defaults to `UsePreviousTasks=yes`, so on upgrade the task was unchecked (registry `Deselected Tasks: desktopicon`) and the stale public desktop shortcut (2026-11-14, no parameters) was not refreshed (the first real-device upgrade pass failed 16/17 for exactly this reason; adding `UsePreviousTasks=no` brought it to 17/17).'),
 ('`[Tasks] desktopicon` drops `checkedonce` so upgrades keep it checked by default and refresh the desktop shortcut', '`[Setup]` sets `UsePreviousTasks=no` (so an old unticked task state is not inherited) and `[Tasks] desktopicon` drops `checkedonce`, so upgrades keep it checked by default and refresh the desktop shortcut'),
 ('the non-elevated probe and tray overflow re-check on the final exe {{PROBE_FINAL}}.', 'the non-elevated probe and tray overflow re-check on the final exe: ' + PROBE_EN + '.'),
 ('{{UPGRADE_TEST}}', UPG_EN),
 ('{{GATES_FINAL}}', GATES_EN),
 ('{{E2E_FINAL}}', E2E_EN),
])

# ---------------- notes ----------------
repall('dist/notes-3.2.1.release.md', [
 ('另外 `[Tasks] desktopicon` 去掉了 `checkedonce`，升级时桌面快捷方式默认保持勾选并刷新为带 `gui` 参数的新快捷方式（以前升级时任务被取消勾选，旧桌面快捷方式过期）。', '另外 `[Tasks] desktopicon` 去掉了 `checkedonce` 且 `[Setup]` 设了 `UsePreviousTasks=no`（不再继承旧版的任务勾选状态），升级时桌面快捷方式默认保持勾选并刷新为带 `gui` 参数的新快捷方式（以前升级时任务被取消勾选，旧桌面快捷方式过期）。'),
 ('`[Tasks] desktopicon` 去掉 `checkedonce`；桌面快捷方式参数', '`[Tasks] desktopicon` 去掉 `checkedonce`；`[Setup] UsePreviousTasks=no`（不继承旧版任务状态）；桌面快捷方式参数'),
 ('In addition `[Tasks] desktopicon` dropped `checkedonce`, so on upgrade the desktop shortcut stays checked by default and is refreshed with the `gui` parameter (previously the task was unchecked on upgrade and the old desktop shortcut went stale).', 'In addition `[Tasks] desktopicon` dropped `checkedonce` and `[Setup]` sets `UsePreviousTasks=no` (no longer inheriting the old task selection), so on upgrade the desktop shortcut stays checked by default and is refreshed with the `gui` parameter (previously the task was unchecked on upgrade and the old desktop shortcut went stale).'),
 ('`[Tasks] desktopicon` drops `checkedonce`; desktop shortcut parameters', '`[Tasks] desktopicon` drops `checkedonce`; `[Setup] UsePreviousTasks=no` (no longer inherits the old task selection); desktop shortcut parameters'),
 ('`DroidExtend-Setup-3.2.1.exe`、本发布说明、Stage15 报告与证据 ZIP 的最终哈希以 `cargo xtask release` 在发布时自动追加到正文末尾的「校验」表为准（占位：Setup `{{SETUP_HASH}}`、本说明 `{{NOTES_HASH}}`、报告 `{{REPORT_HASHES}}`、ZIP `{{ZIP_HASH}}`）。', '`DroidExtend-Setup-3.2.1.exe`、本发布说明、Stage15 报告与证据 ZIP 的最终大小和 SHA256 以正文末尾由 `cargo xtask release` 在发布时自动追加的「校验」表为准。'),
 ('各资产大小与 SHA256 见正文末尾的「校验」表（由 `cargo xtask release` 在发布时自动生成；其中 Setup、本说明、报告与 ZIP 的最终哈希在发布时写入该表，本说明正文中的 `{{SETUP_HASH}}`、`{{NOTES_HASH}}`、`{{REPORT_HASHES}}`、`{{ZIP_HASH}}` 占位符以该表为准）。', '各资产大小与 SHA256 见正文末尾的「校验」表（由 `cargo xtask release` 在发布时自动生成）。'),
 ('Final hashes of `DroidExtend-Setup-3.2.1.exe`, this release note, the Stage15 reports and the evidence ZIP are authoritative in the 「校验」 (checksums) table that `cargo xtask release` appends to the end of the body at publication (placeholders: Setup `{{SETUP_HASH}}`, this note `{{NOTES_HASH}}`, reports `{{REPORT_HASHES}}`, ZIP `{{ZIP_HASH}}`).', 'Sizes and SHA256 of `DroidExtend-Setup-3.2.1.exe`, this release note, the Stage15 reports and the evidence ZIP are authoritative in the 「校验」 (checksums) table that `cargo xtask release` appends to the end of the body at publication.'),
 ('Sizes and SHA256 of every asset are in the 「校验」 (checksums) table at the end of the release body (generated automatically by `cargo xtask release` at publication; final hashes of the Setup, this note, the reports and the ZIP are written to that table at publication, and the `{{SETUP_HASH}}`, `{{NOTES_HASH}}`, `{{REPORT_HASHES}}`, `{{ZIP_HASH}}` placeholders in this note defer to that table).', 'Sizes and SHA256 of every asset are in the 「校验」 (checksums) table at the end of the release body (generated automatically by `cargo xtask release` at publication).'),
])

print('MISSES:', len(miss))
for m in miss: print('  MISS', m)
