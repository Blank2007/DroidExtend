# -*- coding: utf-8 -*-
import io, os, hashlib
ROOT = r'D:\dsh projects\droid-extend'
ZH = os.path.join(ROOT, 'docs', '阶段15-图标托盘激活与安装目录修复.md')
EN = os.path.join(ROOT, 'docs', 'STAGE15_ICONS_TRAY_ACTIVATION_INSTALLER.en.md')
NOTES = os.path.join(ROOT, 'dist', 'notes-3.2.1.release.md')
misses = []
def rep(t, old, new, label):
    if old not in t:
        misses.append(label); return t
    return t.replace(old, new)
def load(p): return io.open(p, 'r', encoding='utf-8', newline='').read()
def save(p, t): io.open(p, 'w', encoding='utf-8', newline='').write(t)
z = load(ZH)
z = rep(z, '**条件 PASS（待最终门禁与独立复核回填）**', '**条件 PASS（最终门禁与独立复核已完成）**', 'zh verdict')
z = rep(z, '**已说明**（真机升级 **17/17**；未知目录待用户确认具体路径，见 §6.2）', '**已说明**（真机升级 **17/17**；未知目录待用户确认具体路径，见 §6.2）', 'zh row2')
save(ZH, z)
e = load(EN)
e = rep(e, '**conditional PASS (pending final gates and independent review backfill)**', '**conditional PASS (final gates and independent review completed)**', 'en verdict')
e = rep(e, 'final gates {{GATES_FINAL}}, final-exe icon/tray probe {{PROBE_FINAL}}, full mirror e2e {{E2E_FINAL}} (target 163/163), real-device installer upgrade 3.2.0→3.2.1 {{UPGRADE_TEST}}, independent verifier {{VERIFIER}}; 3.2.1 release facts are in §5.2.', 'final gates passed (fmt / clippy / tests / verify-version / EN all green; 39 suites / 1465 passed / 0 failed / 4 ignored), final-exe icon/tray probes re-checked (non-elevated activation probe ALL_OK; tray overflow popup first cell shows the D icon), full mirror e2e **163/163**, real-device installer upgrade 3.2.0→3.2.1 **17/17** (frozen Setup silently overwrote in 2.91 s), independent verifier conditional PASS (BLOCKER 0; open MAJOR 0); 3.2.1 release facts are in §5.2.', 'en head')
e = rep(e, '**PASS** (final-exe tray overflow re-check {{PROBE_FINAL}})', '**PASS** (final-exe re-check done: non-elevated activation probe ALL_OK; tray overflow popup first cell shows the D icon)', 'en row1')
e = rep(e, 'The full final-round numbers are {{GATES_FINAL}}, to be backfilled by the lead.', 'All five final-round checks (2026-12-20 22:11–22:12, `gates/summary.txt`) exited 0. The first `tests-en` round exposed a pre-existing test race (`dx-session/tests/server_loopback.rs` `new_connection_replaces_old_and_resets_client_state` counted handshake log lines without waiting); it now waits with `wait_until` (test code only, exe bytes unaffected).', 'en L160')
e = rep(e, 'Final-exe tray overflow re-check {{PROBE_FINAL}}.', 'On the final exe the re-check is done: `probe_tray2.py` (22:04, pid 33224) opened the 「显示隐藏的图标」 (Show hidden icons) overflow popup and its first cell shows the D icon (`tray2/02-overflow-open.png`, `crop-overflow.png`); the non-elevated activation probe was also re-run ALL_OK on the final exe (`probe/`).', 'en L185')
e = rep(e, 'final gates {{GATES_FINAL}}, final-exe icon/tray probe {{PROBE_FINAL}}, full mirror e2e {{E2E_FINAL}}, real-device installer upgrade {{UPGRADE_TEST}}, independent verifier {{VERIFIER}}; the 40-minute stability run was not repeated at the user\'s request (§4.7).', 'final gates passed (39 suites / 1465 passed / 0 failed / 4 ignored), final-exe icon/tray probes re-checked (non-elevated probe ALL_OK; tray overflow popup first cell shows the D icon), full mirror e2e **163/163**, real-device installer upgrade **17/17** (frozen Setup, after the `UsePreviousTasks=no` fix), independent verifier conditional PASS (BLOCKER 0; open MAJOR 0; MINOR 2); the 40-minute stability run was not repeated at the user\'s request (§4.7).', 'en L319')
save(EN, e)
import re
for label, t in (('ZH', z), ('EN', e)):
    print(label, 'remaining:', sorted(set(re.findall(r'\{\{[A-Z0-9_]+\}\}', t))))
print('MISSES:', misses)
nsize = os.path.getsize(NOTES)
nsha = hashlib.sha256(open(NOTES,'rb').read()).hexdigest()
print('NOTES', nsize, nsha)