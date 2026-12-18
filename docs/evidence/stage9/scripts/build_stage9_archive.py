import os, hashlib, zipfile, datetime
root = r'D:\dsh projects\droid-extend'
ev_dir = os.path.join(root, 'docs', 'evidence', 'stage9')
idx_path = os.path.join(ev_dir, 'EVIDENCE-INDEX.md')
zip_name = 'Stage9-Evidence-and-Packaging.zip'
zip_path = os.path.join(root, 'dist', zip_name)
BT = chr(96)
def b(s): return BT + s + BT
def sha(p):
    h = hashlib.sha256()
    with open(p, 'rb') as f:
        for c in iter(lambda: f.read(1 << 20), b''): h.update(c)
    return h.hexdigest()
def sha_bytes(d): return hashlib.sha256(d).hexdigest()
now = datetime.datetime.now().strftime('%Y-%m-%d %H:%M:%S +08:00')
ev_files = []
for dp, dn, fn in os.walk(ev_dir):
    dn[:] = sorted(d for d in dn if d not in ('__pycache__',))
    for n in sorted(fn):
        p = os.path.join(dp, n)
        rel = os.path.relpath(p, ev_dir).replace('\\', '/')
        if rel in ('EVIDENCE-INDEX.md', 'MANIFEST.sha256'): continue
        ev_files.append((rel, p))
ev_files.sort(key=lambda x: x[0])
ev_bytes = sum(os.path.getsize(p) for _, p in ev_files)
docs_rep = [('docs/阶段9-构建与升级链.md', 'Stage9-AcceptanceReport-zh.md'), ('docs/STAGE9_BUILD_AND_UPGRADE.en.md', 'Stage9-AcceptanceReport-en.md')]
rep_ok = [(rel, os.path.join(root, rel), dst) for rel, dst in docs_rep if os.path.isfile(os.path.join(root, rel))]
vr_p = os.path.join(ev_dir, 'verifier-report.md')
la_p = os.path.join(ev_dir, 'lead-addendum.md')
lines = [
  '# 阶段9证据索引 / Stage 9 Evidence Index',
  '',
  '- 生成时间 / Generated: %s by %s（可重跑；原子替换 .tmp）' % (now, b('scripts/build_stage9_archive.py')),
  '- 仓库/分支/HEAD：%s；%s；%s（2026-12-19 06:14:36 Merge branch stage9-packaging into rust-rewrite）' % (b(r'D:\dsh projects\droid-extend'), b('rust-rewrite'), b('8b7fbda')),
  '- 证据范围：%s（本索引除外）共 **%d 个文件 / %s B**（原始证据 16 个 + 本步骤新增 %s、%s、%s）。' % (b('docs/evidence/stage9/'), len(ev_files), format(ev_bytes, ','), b('release/README.md'), b('scripts/build_stage9_archive.py'), b('EVIDENCE-INDEX.md')),
  '- 结论摘要：独立复验 %s — **%s B**，SHA-256 %s，结论 **PASS（本地可验证范围，带边界；无未关闭 BLOCKER/MAJOR）**；%s — %s B，SHA-256 %s（对账 verifier MINOR/OBS，verifier 报告原文未改）。' % (b('verifier-report.md'), format(os.path.getsize(vr_p), ','), b(sha(vr_p)), b('lead-addendum.md'), format(os.path.getsize(la_p), ','), b(sha(la_p))),
  '- 阶段9主题：xtask 构建与升级链（verify-version / hash / build-info / build / release / check）、安装器数据保留策略与 /DELETEUSERDATA、android/build.py keystore 保护、tools/toolchain.lock.json、CI rust.yml 版本与打包校验。' if False else '- 阶段9主题：xtask 构建与升级链（verify-version / hash / build-info / build / release / check）、安装器数据保留策略与 /DELETEUSERDATA、android/build.py keystore 保护、tools/toolchain.lock.json、CI rust.yml 版本与打包校验。',
  '',
  '## 1. 关联报告 / Acceptance reports',
  '',
]
for rel in [r for r in [x[0] for x in docs_rep]]:
    p = os.path.join(root, rel)
    if os.path.isfile(p):
        dst = 'Stage9-AcceptanceReport-zh.md' if 'zh' in rel or '阶段9' in rel else 'Stage9-AcceptanceReport-en.md'
        lines.append('- %s（%s B，SHA-256 %s）；dist 副本 %s' % (b(rel), format(os.path.getsize(p), ','), b(sha(p)), b('dist/' + dst)))
lines += ['']
lines += ['## 2. 文件清单 / Files (all under docs/evidence/stage9/)', '', '| 文件 / File | 字节 / Bytes | SHA-256 |', '| --- | ---: | --- |']
for rel, p in ev_files:
    lines.append('| [%s](%s) | %s | %s |' % (rel, rel, format(os.path.getsize(p), ','), b(sha(p))))
notes_p = os.path.join(root, 'dist', 'notes-3.0.0-beta.10.release.md')
if os.path.isfile(notes_p):
    lines += ['', '- 发布说明 %s 存在（发布时由 tools/release.py 追加校验表，因此此处不固定其字节数/哈希）。' % b('dist/notes-3.0.0-beta.10.release.md')]
lines += ['', '## 3. 归档包 / Evidence archive', '']
lines.append('- 归档文件名：%s（位于仓库 %s）；不包含 dx-app exe / 安装包 / APK（作为独立发布资产由 auto_release 生成）。' % (b('dist/' + zip_name), b('dist/')))
lines.append('- 打包范围：%s 全部（含本索引、verifier-report.md、lead-addendum.md、report.md、原始 16 文件、release/README.md、scripts/）；%s 与 %s；%s 源码（排除 target/、__pycache__、tmp）；%s；%s、%s、%s、%s；%s；%s、%s；根目录 %s（逐文件 SHA-256）。' % (b('docs/evidence/stage9/**'), b('docs/阶段9-构建与升级链.md'), b('docs/STAGE9_BUILD_AND_UPGRADE.en.md'), b('rust/**'), b('tools/installer/**'), b('tools/toolchain.lock.json'), b('tools/release.py'), b('tools/auto_release.py'), b('android/build.py'), b('tests/test_stage9_packaging.py'), b('.github/workflows/ci.yml'), b('.github/workflows/rust.yml'), b('MANIFEST.sha256')))
lines.append('- 打包后清单与校验：见 MANIFEST.sha256（除 MANIFEST 自身外全部条目）；zip 自身大小/SHA-256 为自引用，打包后追加在磁盘本文件末尾「归档后记录」（不改变 zip 内嵌索引的其余内容）。')
open(idx_path, 'w', encoding='utf-8', newline='\n').write('\n'.join(lines) + '\n')
items = []
def add(p, arc=None):
    if not os.path.isfile(p): return False
    items.append((p, arc or os.path.relpath(p, root).replace('\\', '/')))
    return True
add(idx_path, 'docs/evidence/stage9/EVIDENCE-INDEX.md')
for rel, p in ev_files:
    add(p, 'docs/evidence/stage9/' + rel)
for rel, p, dst in rep_ok:
    add(p, rel)
rust_dir = os.path.join(root, 'rust')
for dp, dn, fn in os.walk(rust_dir):
    dn[:] = sorted(d for d in dn if d not in ('target', '__pycache__', '.git', 'tmp'))
    for n in sorted(fn): add(os.path.join(dp, n))
for dp, dn, fn in os.walk(os.path.join(root, 'tools', 'installer')):
    dn[:] = sorted(dn)
    for n in sorted(fn): add(os.path.join(dp, n))
for rel in ['tools/toolchain.lock.json', 'tools/release.py', 'tools/auto_release.py', 'android/build.py', 'tests/test_stage9_packaging.py', '.github/workflows/ci.yml', '.github/workflows/rust.yml']:
    add(os.path.join(root, rel), rel)
items.sort(key=lambda x: x[1])
man = ''.join('%s  %s\n' % (sha(p), arc) for p, arc in items).encode('utf-8')
tmp_zip = zip_path + '.tmp'
with zipfile.ZipFile(tmp_zip, 'w', zipfile.ZIP_DEFLATED, compresslevel=6) as z:
    for p, arc in items: z.write(p, arc)
    z.writestr('MANIFEST.sha256', man)
os.replace(tmp_zip, zip_path)
z = zipfile.ZipFile(zip_path)
names = z.namelist()
bad = z.testzip()
mism = 0
man_lines = z.read('MANIFEST.sha256').decode('utf-8').splitlines()
for line in man_lines:
    h, arc = line.split('  ', 1)
    if hashlib.sha256(z.read(arc)).hexdigest() != h:
        mism += 1; print('MISMATCH', arc)
zsize = os.path.getsize(zip_path); zsha = sha(zip_path)
with open(idx_path, 'a', encoding='utf-8', newline='\n') as f:
    f.write('\n## 归档后记录 / Post-build record\n\n- 最终归档：%s — %s B，SHA-256 %s，%d 个条目（%d 个文件 + MANIFEST.sha256；MANIFEST %d 条、逐条回验 mismatch=%d；testzip=%s）。\n- 说明：zip 内嵌的 EVIDENCE-INDEX.md 为打包前版本（不含本行）；磁盘本索引在打包后追加此行。\n' % (b('dist/' + zip_name), format(zsize, ','), b(zsha), len(names), len(items), len(man_lines), mism, bad))
print('INDEX_WRITTEN', os.path.getsize(idx_path), sha(idx_path))
print('ZIP', zip_path)
print('ZIP_SIZE', zsize, 'ZIP_SHA256', zsha)
print('ZIP_ENTRIES', len(names), 'ITEMS', len(items), 'MANIFEST_ENTRIES', len(man_lines), 'MISMATCH', mism, 'TESTZIP', bad)
print('EV_FILES', len(ev_files), 'EV_BYTES', ev_bytes)
print('VERIFIER', os.path.getsize(vr_p), sha(vr_p))
print('REPORTS', [(r, os.path.getsize(p), sha(p)) for r, p, d in rep_ok])