# -*- coding: utf-8 -*-
import hashlib, os, subprocess
ROOT = r'D:\dsh projects\droid-extend'
BT = chr(96)
def P(*a): return os.path.join(ROOT, *a)
def rd(p): return open(p, 'r', encoding='utf-8').read()
def wr(p, t): open(p, 'w', encoding='utf-8', newline='\n').write(t)
def sha(p): return hashlib.sha256(open(p, 'rb').read()).hexdigest()
def fix(s): return s.replace('@BT@', BT).replace('@BS@', chr(92))

# 1. notes
np = P('dist', 'notes-3.2.2.release.md')
t = rd(np)
old_sha = sha(np); old_size = os.path.getsize(np)
t = t.replace(chr(92) + BT, BT)
t = t.replace('；exe 50723fe4… + APK vc82）。', '）。').replace('; exe 50723fe4… + APK vc82).', ').')
wr(np, t)
notes_sha = sha(np); notes_size = os.path.getsize(np); NOTES_SIZE = '{:,}'.format(notes_size)
print('NOTES old', old_size, old_sha, '-> new', notes_size, notes_sha)

# 2. reports
zh = P('docs', '阶段16-修复跨重启后虚拟屏无法启用与错误信息.md')
en = P('docs', 'STAGE16_FIX_CROSS_REBOOT_VDD_ENABLE_AND_ERRORS.en.md')
for p in (zh, en):
    t = rd(p).replace(chr(92) + BT, BT)
    t = t.replace('21,744', NOTES_SIZE).replace(old_sha, notes_sha)
    wr(p, t)
def setline(p, n, new):
    a = rd(p).split('\n')
    a[n-1] = fix(new)
    wr(p, '\n'.join(a))
setline(zh, 151, '| @BT@dist/DroidExtend-Setup-3.2.2.exe@BT@ | 28,338,063 | @BT@0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697@BT@ | 已冻结（2026-12-21 02:17:28，内嵌定稿 README；冻结后不可重建） |')
setline(zh, 153, '| @BT@dist/Stage16-AcceptanceReport-zh.md@BT@ / @BT@-en.md@BT@ | — | 发布后回填（见 §5.2） | 本报告发布快照 |')
setline(zh, 154, '| @BT@dist/Stage16-Evidence-and-Release.zip@BT@ | — | 见 §5.2 | 证据归档 |')
setline(zh, 243, '| @BT@build/@BT@ | @BT@build_exe.log@BT@、@BT@build_apk.log@BT@、@BT@build_setup.log@BT@ 与 @BT@verify-version@BT@ 日志、产物哈希 |')
setline(zh, 248, '| @BT@upgrade/@BT@ | 3.2.1→3.2.2 静默升级真机证据（20/20；@BT@result.json@BT@、@BT@probe.log@BT@、@BT@probe-upgrade.log@BT@） |')
setline(en, 151, '| @BT@dist/DroidExtend-Setup-3.2.2.exe@BT@ | 28,338,063 | @BT@0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697@BT@ | Frozen (2026-12-21 02:17:28, embedding the final README; must not be rebuilt once frozen) |')
setline(en, 153, '| @BT@dist/Stage16-AcceptanceReport-zh.md@BT@ / @BT@-en.md@BT@ | — | Backfilled after release (see §5.2) | Release snapshots of this report |')
setline(en, 154, '| @BT@dist/Stage16-Evidence-and-Release.zip@BT@ | — | See §5.2 | Evidence archive |')
setline(en, 243, '| @BT@build/@BT@ | @BT@build_exe.log@BT@, @BT@build_apk.log@BT@, @BT@build_setup.log@BT@, @BT@verify-version@BT@ log and artifact hashes |')
setline(en, 248, '| @BT@upgrade/@BT@ | 3.2.1→3.2.2 silent real-device upgrade evidence (20/20; @BT@result.json@BT@, @BT@probe.log@BT@, @BT@probe-upgrade.log@BT@) |')

# 3. ADR / devlog / CHANGELOG: strip backtick escapes only on lines changed vs HEAD; update notes hash
git = r'D:\probe_test\git\cmd\git.exe'
for rel in ['docs/ADR.md', 'docs/ADR.en.md', '开发日志.md', 'CHANGELOG.en.md']:
    p = P(*rel.split('/'))
    t = rd(p)
    t = t.replace('21,744', NOTES_SIZE).replace(old_sha, notes_sha)
    head = subprocess.run([git, '-C', ROOT, 'show', 'HEAD:' + rel], capture_output=True).stdout.decode('utf-8')
    old_lines = set(head.split('\n'))
    out = []
    for ln in t.split('\n'):
        if (chr(92) + BT) in ln and ln not in old_lines:
            ln = ln.replace(chr(92) + BT, BT)
        out.append(ln)
    wr(p, '\n'.join(out))
print('done')
