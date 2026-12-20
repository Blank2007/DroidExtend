# -*- coding: utf-8 -*-
import os
ROOT = r'D:\dsh projects\droid-extend'
def P(*a): return os.path.join(ROOT, *a)
def rd(p): return open(p, 'r', encoding='utf-8').read()
def wr(p, t): open(p, 'w', encoding='utf-8', newline='\n').write(t)
def setline(rel, n, new):
    p = P(*rel.split('/')); a = rd(p).split('\n'); old = a[n-1]; a[n-1] = new; wr(p, '\n'.join(a)); print(rel, n, 'OK' if old != new else 'same')
setline('开发日志.md', 6530, '- **产物**：`dist/dx-app-3.2.2.exe` 5,573,632 B `50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649`（`--version` = DroidExtend 3.2.2 (stage 7: gui-app-integration)；已复制 `stage\\DroidExtend.exe`、`stage16\\DroidExtend.exe`）；`dist/DroidExtend.apk` 157,987 B `4f679f7bb6b2f418d043636079bb4e5f244eaebb8cc7f451da2735fa2de26d99`（vc82/3.2.2，已 `adb install -r` 到手机 `d1de99c4`，`dumpsys` 确认 82/3.2.2）；`DroidExtend-Setup-3.2.2.exe` 已冻结（2026-12-21 02:17:28，内嵌定稿 README），28,338,063 B / SHA256 0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697。')
setline('CHANGELOG.en.md', 6901, '- **Artifacts**: `dist/dx-app-3.2.2.exe` 5,573,632 B `50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649` (`--version` = DroidExtend 3.2.2 (stage 7: gui-app-integration); copied to `stage\\DroidExtend.exe` and `stage16\\DroidExtend.exe`); `dist/DroidExtend.apk` 157,987 B `4f679f7bb6b2f418d043636079bb4e5f244eaebb8cc7f451da2735fa2de26d99` (vc82/3.2.2, installed with `adb install -r` to the phone `d1de99c4` and confirmed as 82/3.2.2 by `dumpsys`); `DroidExtend-Setup-3.2.2.exe` is frozen (2026-12-21 02:17:28, final README embedded), 28,338,063 B / SHA256 0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697.')
setline('docs/ADR.md', 585, '**发布**：3.2.2 待发布；发布时间、release id、发布提交与 tag、CI run、verifier 结论与 6 资产大小/SHA256 待 3.2.2 发布后回填（见 §5.2）；`DroidExtend-Setup-3.2.2.exe` 大小 28,338,063、SHA256 0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697；证据归档见 `docs/evidence/stage16/`。')
setline('docs/ADR.en.md', 582, '**Release**: 3.2.2 is pending release; publication time, release id, release commit and tag, CI run, verifier conclusion and the sizes/SHA256 of the 6 assets are to be backfilled after 3.2.2 is published (see section 5.2); `DroidExtend-Setup-3.2.2.exe` size 28,338,063, SHA256 0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697; evidence archive at `docs/evidence/stage16/`.')
# clean duplicate e2e tail in reports
for rel, old, new in [('docs/阶段16-修复跨重启后虚拟屏无法启用与错误信息.md', '；exe 50723fe4… + APK vc82） | §4.4 |', '） | §4.4 |'), ('docs/STAGE16_FIX_CROSS_REBOOT_VDD_ENABLE_AND_ERRORS.en.md', '; exe 50723fe4… + APK vc82) | §4.4 |', ') | §4.4 |')]:
    p = P(*rel.split('/')); t = rd(p); n = t.count(old); t = t.replace(old, new); wr(p, t); print(rel, 'dupfix', n)
