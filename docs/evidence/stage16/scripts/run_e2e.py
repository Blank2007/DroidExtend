# -*- coding: utf-8 -*-
import subprocess, sys, os, time, shutil
E2E = r'D:\probe_test\stage11-e2e'
ev = os.path.join(E2E, 'evidence', 'real-full')
backup = os.path.join(E2E, 'evidence', 'real-full-stage15')
if os.path.isdir(ev):
    if os.path.isdir(backup): shutil.rmtree(backup)
    shutil.move(ev, backup)
os.makedirs(ev, exist_ok=True)
log = r'D:\probe_test\stage16\e2e-final.log'
t0=time.time()
env=dict(os.environ, PYTHONIOENCODING='utf-8')
with open(log,'w',encoding='utf-8') as f:
    p=subprocess.run([sys.executable,'-u',os.path.join(E2E,'real11_full.py'),'--phase','all'],cwd=E2E,stdout=f,stderr=subprocess.STDOUT,env=env)
print('e2e exit=%s elapsed=%.1fs log=%s' % (p.returncode, time.time()-t0, log))
print(open(log,encoding='utf-8',errors='replace').read()[-3000:])
