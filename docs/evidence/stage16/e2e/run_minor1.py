# -*- coding: utf-8 -*-
import subprocess, sys, os, json, time
E2E = r'D:\probe_test\stage11-e2e'
EV = os.path.join(E2E, 'evidence', 'real-full')
log = r'D:\probe_test\stage16\e2e-minor1-rerun.log'
t0 = time.time()
env = dict(os.environ, PYTHONIOENCODING='utf-8')
with open(log, 'w', encoding='utf-8') as f:
    p = subprocess.run([sys.executable, '-u', os.path.join(E2E, 'real11_full.py'), '--phase', 'minor1'], cwd=E2E, stdout=f, stderr=subprocess.STDOUT, env=env)
print('minor1 rerun exit=%s elapsed=%.1fs' % (p.returncode, time.time()-t0))
new = json.load(open(os.path.join(EV, 'summary.json'), encoding='utf-8'))
full = json.load(open(os.path.join(EV, 'summary-all-162of163.json'), encoding='utf-8'))
full['results'].update(new['results'])
full['finished_at'] = new.get('finished_at', full.get('finished_at'))
full['note'] = 'mirror60/mirror30/mirror120/auto/ui from the 01:58-02:04 run; minor1 rerun at 02:08 after temporarily removing the user autostart task (environment cleanup, no product change)'
json.dump(full, open(os.path.join(EV, 'summary.json'), 'w', encoding='utf-8'), ensure_ascii=False, indent=2)
r = full['results']
tot_p = sum(v['pass'] for v in r.values()); tot_t = sum(v['total'] for v in r.values())
print('merged total %d/%d | minor1 %d/%d' % (tot_p, tot_t, r['minor1']['pass'], r['minor1']['total']))
print(open(log, encoding='utf-8').read()[-1500:])
