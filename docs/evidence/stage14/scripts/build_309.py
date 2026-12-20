# -*- coding: utf-8 -*-
import hashlib, os, shutil, subprocess, sys
from pathlib import Path
rust = Path(r'D:\dsh projects\droid-extend\rust')
dist = Path(r'D:\dsh projects\droid-extend\dist')
bak_t = Path(r'D:\probe_test\stage14\Cargo.toml.320.bak')
bak_l = Path(r'D:\probe_test\stage14\Cargo.lock.320.bak')
log = Path(r'D:\probe_test\stage14\build_exe_309_final.log')
t = bak_t.read_text(encoding='utf-8')
l = bak_l.read_text(encoding='utf-8')
t2 = t.replace('version = "3.2.0"', 'version = "3.0.9"', 1)
assert t2 != t
lines = l.split('\n')
out = []
prev = ''
for line in lines:
    if line == 'version = "3.2.0"' and prev.startswith('name = "') and (prev.startswith('name = "dx-') or prev == 'name = "xtask"'):
        line = 'version = "3.0.9"'
    out.append(line); prev = line
l2 = '\n'.join(out)
assert l2.count('version = "3.0.9"') == 11, l2.count('version = "3.0.9"')
try:
    (rust/'Cargo.toml').write_text(t2, encoding='utf-8', newline='')
    (rust/'Cargo.lock').write_text(l2, encoding='utf-8', newline='')
    env = dict(os.environ); env['CARGO_TERM_COLOR'] = 'never'
    with open(log, 'w', encoding='utf-8') as f:
        r = subprocess.run([r'C:\Users\15530\.rustup\toolchains\1.100.1-x86_64-pc-windows-msvc\bin\cargo.exe', 'build', '-p', 'dx-app', '--release', '--offline', '--target-dir', str(rust/'target')], cwd=str(rust), env=env, stdout=f, stderr=subprocess.STDOUT)
    print('cargo_exit', r.returncode, flush=True)
    if r.returncode == 0:
        src = rust/'target'/'release'/'dx-app.exe'
        dst = dist/'dx-app-3.0.9.exe'
        shutil.copy2(src, dst)
        data = dst.read_bytes()
        print('built', dst, len(data), hashlib.sha256(data).hexdigest(), flush=True)
finally:
    shutil.copy2(bak_t, rust/'Cargo.toml')
    shutil.copy2(bak_l, rust/'Cargo.lock')
    print('restored', flush=True)