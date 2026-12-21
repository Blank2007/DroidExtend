#!/usr/bin/env python3
"""Build the deterministic Stage 17 evidence archive and generated indexes.

Usage:
  python build_stage17_archive.py            # write generated files + ZIP
  python build_stage17_archive.py --no-zip   # only write generated files
"""
import hashlib
import os
import sys
import zipfile
from datetime import datetime, timezone

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '..', '..', '..', '..'))
EV_REL = 'docs/evidence/stage17'
EV = os.path.join(ROOT, 'docs', 'evidence', 'stage17')
ZIP_REL = 'dist/Stage17-Evidence-and-Release.zip'
ZIP_PATH = os.path.join(ROOT, 'dist', 'Stage17-Evidence-and-Release.zip')
GENERATED = ['EVIDENCE-INDEX.md', 'SUMMARY.md', 'INVENTORY.txt']

EXTERNAL = [
    'docs/STAGE17_ACCEPTANCE_REPORT.md',
    'docs/STAGE17_ACCEPTANCE_REPORT.en.md',
    'dist/notes-3.3.0.release.md',
]

GROUP_LABELS = {
    'build': '构建与产物（日志、ARTIFACTS.txt）',
    'e2e': '全量镜像 e2e（163/163）',
    'gates': '门禁日志（最终轮与许可改动后复跑）',
    'verify': '真机功能探针 verify_330b（46/46）',
    'quick17b': '17b 真机实测（AMD 610M + hevc_amf、主界面采集显卡）',
    'autoexit': 'Android 5 秒自动退出探针（T1）',
    'touch-ab': '触摸关闭卡顿 A/B 定位实验',
    'probe': '手机设置截图与 ffmpeg ddagrab+AMF 参数实验',
    'scripts': '探针 / 实验 / 门禁 / 归档脚本',
    'repo': '冻结源文件快照（58 修改文件 + 7 上下文文件 + 2 份报告）',
    'release': '发布时快照说明',
    '验收报告': '验收报告（中英）',
    '发布说明（notes）': '发布说明 notes-3.3.0.release.md',
}

def sha256_file(path):
    h = hashlib.sha256()
    with open(path, 'rb') as f:
        while True:
            b = f.read(1 << 20)
            if not b:
                break
            h.update(b)
    return h.hexdigest()

def group_of(rel):
    if rel.startswith(EV_REL + '/'):
        sub = rel[len(EV_REL) + 1:]
        if '/' in sub:
            top = sub.split('/', 1)[0]
            return GROUP_LABELS.get(top, top)
        return '证据顶层'
    if rel.startswith('docs/STAGE17'):
        return '验收报告'
    if rel.startswith('dist/notes-'):
        return '发布说明（notes）'
    return '其他'

def collect():
    files = []
    for base, dirs, names in os.walk(EV):
        dirs.sort()
        for n in sorted(names):
            if base == EV and n in GENERATED:
                continue
            full = os.path.join(base, n)
            rel = os.path.relpath(full, ROOT).replace(os.sep, '/')
            files.append(rel)
    for rel in EXTERNAL:
        full = os.path.join(ROOT, rel)
        if not os.path.isfile(full):
            raise SystemExit('missing external file: ' + rel)
        files.append(rel)
    return sorted(set(files))

def build_summary(files, total_bytes):
    now = datetime.now(timezone.utc).strftime('%Y-%m-%d %H:%M UTC')
    groups = {}
    for rel in files:
        groups.setdefault(group_of(rel), []).append(rel)
    def info(rel):
        full = os.path.join(ROOT, rel)
        return os.path.getsize(full), sha256_file(full)
    notes_size, notes_sha = info('dist/notes-3.3.0.release.md')
    zh_size, zh_sha = info('docs/STAGE17_ACCEPTANCE_REPORT.md')
    en_size, en_sha = info('docs/STAGE17_ACCEPTANCE_REPORT.en.md')
    lines = [
        '# Stage 17 Evidence — Summary',
        '',
        'DroidExtend 3.3.0 (Stage 17): live metrics and capture GPU on the main window, capture GPU switching, touch-off stutter fix (dynamic tcp:27184 reverse + Android input queue clear), ddagrab + AMF / cross-adapter NVENC, Android 5-second auto-exit, NVIDIA Control Panel explanation, and MITNC-1.0 license.',
        '',
        '- Repository: DroidExtend (`rust-rewrite`), baseline 3.2.2 (vc82) → target 3.3.0 (vc84), APP_DATE=2026-12-22',
        '- Archive generated: ' + now,
        '- Payload files: %d (%s bytes)' % (len(files), format(total_bytes, ',')),
        '- Deterministic ZIP: `' + ZIP_REL + '` (payload + `EVIDENCE-INDEX.md`, `SUMMARY.md`, `INVENTORY.txt`, `MANIFEST.sha256`)',
        '',
        '## Final artifacts (release snapshot)',
        '',
        '| Artifact | Size (bytes) | SHA-256 |',
        '| --- | ---: | --- |',
        '| `dist/dx-app-3.3.0.exe` | 5,668,352 | `219a782a61cefd238fcfc992d5925ee62ba1d0449a99051d190c428ffb71187b` |',
        '| `dist/DroidExtend.apk` (vc84 / 3.3.0) | 162,083 | `d34c8763cf354c1fc1dfe9d6c14d6814167a7a502813ea79d31bb3c2ecf4907c` |',
        '| `dist/DroidExtend-Setup-3.3.0.exe` | 28,378,688 | `430cbc9427981d62232c518b5b3a87ce21addfabb7c25cbd156e42bc54b4464a` |',
        '| `dist/notes-3.3.0.release.md` (release-time) | %s | `%s` |' % (format(notes_size, ','), notes_sha),
        '| `docs/STAGE17_ACCEPTANCE_REPORT.md` | %s | `%s` |' % (format(zh_size, ','), zh_sha),
        '| `docs/STAGE17_ACCEPTANCE_REPORT.en.md` | %s | `%s` |' % (format(en_size, ','), en_sha),
        '',
        '## Verification at a glance',
        '',
        '- User feedback: m76131 (four items: main-window metrics/capture GPU, capture GPU switching, touch-off ~1 s stutter, NVIDIA Control Panel) + m77937 (three follow-ups: AMD iGPU + AMF no picture, main-window capture GPU not following, Android auto-exit) + m79020 (license → MITNC-1.0).',
        '- Gates (`gates/`): fmt exit 0, clippy exit 0, workspace tests 39 suites / 1492 passed / 0 failed / 4 ignored, `verify-version` PASS (3.3.0, versionCode 84, 24 literals), `DX_SYSTEM_LANG=en` `stage7_cli` 28 passed; re-run at 03:11 after the MITNC-1.0 change and passed (`gates/gates-license.log`).',
        '- Real-device feature probe (`verify/`): `verify_330b.py` 46/46 PASS on exe `fcdebe87…` + APK vc83 — A automatic/NVIDIA native metrics + capture GPU + 0 behind; B explicit AMD skips native and renders via ddagrab; C UI dropdown persisted, touch toggle adds/removes 27184, keep-link keeps only 27183, no replay, 0 behind.',
        '- Full mirror e2e (`e2e/`): 163/163 PASS on exe `fcdebe87…` + APK vc83 (mirror60 47, mirror30 24, mirror120 24, auto 26, ui 20, minor1 22).',
        '- 17b real-device measurement (`quick17b/`): exe `C89D4D64…` + APK vc84, `capture_gpu=1|AMD Radeon(TM) 610M` + `encoder=hevc_amf` + mirror 60 → ddagrab captures 2560x1600@60, AMF encodes, first frame rendered, 521 frames dropped 0; main window shows capture GPU before/while streaming and live metrics (`采集 61 fps / 发送 6.4 Mbps / 手机 60 fps / 上屏 21 ms`).',
        '- Android auto-exit (`autoexit/`): T1 5.41 s / 5.43 s from host stop to the phone app leaving the foreground; setting on by default, can be disabled, never fires if never connected.',
        '- User confirmation: m78702 confirmed on device (「实测正常了 不要再测试了」); m78913 approved direct release; m79229 chose publish now.',
        '- License: MITNC-1.0 (MIT + NO CLAUDE, SPDX `LicenseRef-MITNC-1.0`; source-available, not OSI open source; Anthropic, PBC and affiliates excluded); third-party licenses preserved; APK/exe/Setup rebuilt after the change.',
        '',
        '## Boundaries (honest record)',
        '',
        '- No independent verifier was dispatched; testing was stopped and the release published directly at the user request (m78702 / m78913).',
        '- 40-minute GUI stability was not rerun (carries forward the stage 13 early-ended record; no PASS claim).',
        '- 17b did not rerun full e2e or `verify_330b`; those passed on the pre-17b exe `fcdebe87…` + APK vc83.',
        '- The final exe `219a782a…` / APK `d34c8763…` / Setup `430cbc94…` differ from the device-tested `C89D4D64…` + APK `e8254f4d…` only in finalized text, APP_DATE, two equivalent code spellings and the MITNC-1.0 license change; they were not re-tested on device.',
        '',
        '## Contents by group',
        '',
    ]
    order = list(GROUP_LABELS.keys()) + ['证据顶层', '其他']
    for g in order:
        if g not in groups:
            continue
        lines.append('### %s (%d files, %s bytes)' % (g, len(groups[g]), format(sum(os.path.getsize(os.path.join(ROOT, r)) for r in groups[g]), ',')))
        lines.append('')
        for rel in groups[g]:
            lines.append('- `' + rel + '`')
        lines.append('')
    lines += [
        '## Notes',
        '',
        '- `release/PRE-RELEASE-NOTE.md` records the release-time snapshot; `release-record.md`, GitHub Release/CI API snapshots and CI logs are added after publication in `docs/evidence/stage17/release/` and are not part of the ZIP.',
        '- `dist/` notes/reports and the ZIP are release-time snapshots and are not rewritten after release; docs copies are backfilled with §5.2 and release facts.',
        '',
    ]
    return '\n'.join(lines)

def build_index(files, total_bytes):
    now = datetime.now(timezone.utc).strftime('%Y-%m-%d %H:%M UTC')
    groups = {}
    for rel in files:
        groups.setdefault(group_of(rel), []).append(rel)
    lines = [
        '# Stage 17 Evidence Index — DroidExtend 3.3.0',
        '',
        '- Generated: ' + now,
        '- Payload: %d files / %s bytes (excluding generated index files and MANIFEST.sha256)' % (len(files), format(total_bytes, ',')),
        '- Version: 3.3.0 / versionCode 84 / APP_DATE=2026-12-22 (baseline 3.2.2 / vc82)',
        '- ZIP: `' + ZIP_REL + '` (deterministic; contains the payload plus `EVIDENCE-INDEX.md`, `SUMMARY.md`, `INVENTORY.txt`, `MANIFEST.sha256`)',
        '- Acceptance status: conditional PASS (user real-device confirmation; released directly at user request; no independent verifier; 40-minute stability not rerun)',
        '',
        '## Group statistics',
        '',
        '| Group | Files | Bytes |',
        '| --- | ---: | ---: |',
    ]
    order = list(GROUP_LABELS.keys()) + ['证据顶层', '其他']
    for g in order:
        if g not in groups:
            continue
        lines.append('| %s | %d | %s |' % (g, len(groups[g]), format(sum(os.path.getsize(os.path.join(ROOT, r)) for r in groups[g]), ',')))
    lines += ['', '## All payload files', '', '| Path | Size (bytes) | SHA-256 |', '| --- | ---: | --- |']
    for rel in files:
        full = os.path.join(ROOT, rel)
        lines.append('| `%s` | %d | `%s` |' % (rel, os.path.getsize(full), sha256_file(full)))
    lines.append('')
    return '\n'.join(lines)

def build_inventory(files):
    out = []
    for rel in files:
        full = os.path.join(ROOT, rel)
        out.append('%s  %10d  %s' % (sha256_file(full), os.path.getsize(full), rel))
    return '\n'.join(out) + '\n'

def write_text(path, text):
    data = text.replace('\r\n', '\n').encode('utf-8')
    with open(path, 'wb') as f:
        f.write(data)

def deterministic_zip(entries, dest):
    tmp = dest + '.part'
    with zipfile.ZipFile(tmp, 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for rel in sorted(entries):
            full = os.path.join(ROOT, rel)
            zi = zipfile.ZipInfo(rel, date_time=(1980, 1, 1, 0, 0, 0))
            zi.compress_type = zipfile.ZIP_DEFLATED
            zi.create_system = 0
            zi.external_attr = 0o100644 << 16
            with open(full, 'rb') as f:
                z.writestr(zi, f.read())
    os.replace(tmp, dest)

def main():
    files = collect()
    total_bytes = sum(os.path.getsize(os.path.join(ROOT, rel)) for rel in files)
    for n in GENERATED:
        p = os.path.join(EV, n)
        if os.path.exists(p):
            os.remove(p)
    write_text(os.path.join(EV, 'EVIDENCE-INDEX.md'), build_index(files, total_bytes))
    write_text(os.path.join(EV, 'SUMMARY.md'), build_summary(files, total_bytes))
    write_text(os.path.join(EV, 'INVENTORY.txt'), build_inventory(files))
    for n in GENERATED:
        files.append(EV_REL + '/' + n)
    files = sorted(set(files))
    manifest_rows = []
    for rel in files:
        if rel == EV_REL + '/MANIFEST.sha256':
            continue
        full = os.path.join(ROOT, rel)
        manifest_rows.append('%s  %10d  %s' % (sha256_file(full), os.path.getsize(full), rel))
    manifest_path = os.path.join(EV, 'MANIFEST.sha256')
    with open(manifest_path, 'wb') as f:
        f.write(('\n'.join(manifest_rows) + '\n').encode('utf-8'))
    files.append(EV_REL + '/MANIFEST.sha256')
    files = sorted(set(files))
    print('payload files before generated: %d, total bytes before generated: %s' % (len(files) - 4, format(total_bytes, ',')))
    print('entries: %d, manifest rows: %d' % (len(files), len(manifest_rows)))
    if '--no-zip' not in sys.argv:
        deterministic_zip(files, ZIP_PATH)
        zsha = sha256_file(ZIP_PATH)
        print('zip: %s entries=%d bytes=%d sha256=%s' % (ZIP_REL, len(files), os.path.getsize(ZIP_PATH), zsha))
        with zipfile.ZipFile(ZIP_PATH) as z:
            bad = z.testzip()
            names = set(z.namelist())
        print('testzip=%r missing=%d extra=%d' % (bad, len(set(files) - names), len(names - set(files))))

if __name__ == '__main__':
    main()
