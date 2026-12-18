import os, sys, hashlib, zipfile, datetime
root = r'D:\dsh projects\droid-extend'
ev_dir = os.path.join(root, 'docs', 'evidence', 'stage8')
idx_path = os.path.join(ev_dir, 'EVIDENCE-INDEX.md')
zip_name = 'Stage8-Evidence-and-Android-Client.zip'
zip_path = os.path.join(root, 'dist', zip_name)
old_zip = os.path.join(root, 'dist', 'Stage8-Evidence-and-Android.zip')
BT = chr(96)
def b(s): return BT + s + BT
def sha(p):
    h = hashlib.sha256()
    with open(p, 'rb') as f:
        for c in iter(lambda: f.read(1 << 20), b''): h.update(c)
    return h.hexdigest()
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
ext_docs = []
for rel in ['docs/阶段8-Android客户端适配.md', 'docs/STAGE8_ANDROID_CLIENT_AUTH.en.md']:
    p = os.path.join(root, rel)
    if os.path.isfile(p): ext_docs.append((rel, p))
# payload count (including index) computed below
lines = [
  '# 阶段8证据索引 / Stage 8 Evidence Index',
  '',
  'Regenerated on %s by %s (pack_evidence.py + index pass + docs/verifier inclusion). All hashes are SHA-256 of the files as archived under %s. Index covers **%d files / %s bytes** (excluding this index itself).' % (now, b('scripts/build_stage8_archive.py'), b('docs/evidence/stage8/'), len(ev_files), format(sum(os.path.getsize(p) for _, p in ev_files), ',')),
  '',
  '| 文件 / File | 字节 / Bytes | SHA-256 |',
  '| --- | ---: | --- |',
]
for rel, p in ev_files:
    lines.append('| [%s](%s) | %d | %s |' % (rel, rel, os.path.getsize(p), b(sha(p))))
lines += ['', '## 关联文档与发布说明 / Associated documents and release notes', '']
for rel, p in ext_docs:
    lines.append('- %s — %s B, SHA-256 %s' % (b(rel), format(os.path.getsize(p), ','), b(sha(p))))
if os.path.isfile(os.path.join(root, 'dist', 'notes-3.0.0-beta.9.release.md')):
    lines.append('- %s — 发布说明（发布时由 tools/release.py 追加校验表，因此此处不固定其字节数/哈希）' % b('dist/notes-3.0.0-beta.9.release.md'))
if not ext_docs:
    lines.append('- （docs 阶段8报告中英文尚未落盘；本索引生成时点无对应文件）')
lines += ['', '## 归档包 / Evidence archive', '']
lines.append('- 归档文件名：%s（位于仓库 %s）' % (b(zip_name), b('dist/')))
lines.append('- 打包范围：' + '；'.join([b('docs/evidence/stage8/**') + ' 全部（含本索引与 ' + b('verifier-report.md') + '）', b('docs/阶段8-Android客户端适配.md') + ' 与 ' + b('docs/STAGE8_ANDROID_CLIENT_AUTH.en.md'), b('android/src/com/droidextend/*.java') + '（15 个）与 ' + b('android/test/*.java') + '（3 个）', b('android/build.py') + '、' + b('android/AndroidManifest.xml') + '、' + b('android/make_icon.py') + '、' + b('android/res/**'), b('.github/workflows/ci.yml'), b('rust/**') + ' 全部源码（排除 target/、__pycache__、tmp）', b('bin/dx-app-3.0.0-beta.9.exe') + '（发布 dx-app 二进制，4,876,288 B）', b('tools/auto_release.py') + '、' + b('tools/release.py') + '（发布脚本）', '根目录 ' + b('MANIFEST.sha256') + '（逐文件 SHA-256）']) + '。')
lines.append('- 打包后清单与校验（写入 MANIFEST.sha256，除 MANIFEST 自身外全部条目）：见归档后的交付回报；因本索引位于 zip 内，zip 自身的大小/SHA-256 为自引用，打包后追加在磁盘本文件末尾（不改变 zip 内嵌索引的其余内容）。')
open(idx_path, 'w', encoding='utf-8', newline='\n').write('\n'.join(lines) + '\n')
# ---- collect zip items ----
items = []
def add(p, arc=None):
    if not os.path.isfile(p): return False
    items.append((p, arc or os.path.relpath(p, root).replace('\\', '/')))
    return True
add(idx_path, 'docs/evidence/stage8/EVIDENCE-INDEX.md')
for rel, p in ev_files:
    add(p, 'docs/evidence/stage8/' + rel)
for rel, p in ext_docs:
    add(p, rel)
for dp, dn, fn in os.walk(os.path.join(root, 'android', 'src', 'com', 'droidextend')):
    for n in sorted(fn):
        if n.endswith('.java'): add(os.path.join(dp, n))
for n in sorted(os.listdir(os.path.join(root, 'android', 'test'))):
    if n.endswith('.java'): add(os.path.join(root, 'android', 'test', n))
for rel in ['android/build.py', 'android/AndroidManifest.xml', 'android/make_icon.py', '.github/workflows/ci.yml']:
    add(os.path.join(root, rel), rel)
res_dir = os.path.join(root, 'android', 'res')
if os.path.isdir(res_dir):
    for dp, dn, fn in os.walk(res_dir):
        for n in sorted(fn): add(os.path.join(dp, n))
# Rust source (exclude build outputs/tmp)
rust_dir = os.path.join(root, 'rust')
if os.path.isdir(rust_dir):
    for dp, dn, fn in os.walk(rust_dir):
        dn[:] = sorted(d for d in dn if d not in ('target', '__pycache__', '.git', 'tmp'))
        for n in sorted(fn): add(os.path.join(dp, n))
for rel in ['tools/auto_release.py', 'tools/release.py']:
    add(os.path.join(root, rel), rel)
dx_exe = os.path.join(root, 'dist', 'dx-app-3.0.0-beta.9.exe')
if os.path.isfile(dx_exe): add(dx_exe, 'bin/dx-app-3.0.0-beta.9.exe')
items.sort(key=lambda x: x[1])
man = ''.join('%s  %s\n' % (sha(p), arc) for p, arc in items).encode('utf-8')
tmp_zip = zip_path + '.tmp'
with zipfile.ZipFile(tmp_zip, 'w', zipfile.ZIP_DEFLATED, compresslevel=6) as z:
    for p, arc in items: z.write(p, arc)
    z.writestr('MANIFEST.sha256', man)
os.replace(tmp_zip, zip_path)
if os.path.exists(old_zip):
    os.remove(old_zip)
# verify
z = zipfile.ZipFile(zip_path)
names = z.namelist()
bad = z.testzip()
mism = 0
man_lines = z.read('MANIFEST.sha256').decode('utf-8').splitlines()
for line in man_lines:
    h, arc = line.split('  ', 1)
    if hashlib.sha256(z.read(arc)).hexdigest() != h: mism += 1; print('MISMATCH', arc)
zsize = os.path.getsize(zip_path); zsha = sha(zip_path)
# post-append zip size/sha to disk index (not embedded; self-reference)
with open(idx_path, 'a', encoding='utf-8', newline='\n') as f:
    f.write('\n## 归档后记录 / Post-build record\n\n- 最终归档：%s — %s B，SHA-256 %s，%d 个条目（%d 个文件 + MANIFEST.sha256；MANIFEST %d 条、逐条回验 mismatch=%d）。\n- 说明：zip 内嵌的 EVIDENCE-INDEX.md 为打包前版本（不含本行）；磁盘本索引在打包后追加此行。\n' % (b('dist/' + zip_name), format(zsize, ','), b(zsha), len(names), len(items), len(man_lines), mism))
print('INDEX_WRITTEN', os.path.getsize(idx_path), sha(idx_path))
print('ZIP', zip_path)
print('ZIP_SIZE', zsize, 'ZIP_SHA256', zsha)
print('ZIP_ENTRIES', len(names), 'ITEMS', len(items), 'MANIFEST_ENTRIES', len(man_lines), 'MISMATCH', mism, 'TESTZIP', bad)
print('OLD_ZIP_EXISTS', os.path.exists(old_zip))
print('DOCS_REPORTS', [r for r,_ in ext_docs])
print('VERIFIER', os.path.isfile(os.path.join(ev_dir, 'verifier-report.md')), sha(os.path.join(ev_dir, 'verifier-report.md')) if os.path.isfile(os.path.join(ev_dir, 'verifier-report.md')) else '-')
print('ANDROID_JAVA', len([1 for _,a in items if a.startswith('android/src/')]), len([1 for _,a in items if a.startswith('android/test/')]))
print('EV_FILES', len(ev_files))