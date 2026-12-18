import json, os, sys, glob, hashlib
root = r'D:\dsh projects\droid-extend\tools\tmp\stage6-touch\evidence'
for d in sorted(os.listdir(root)):
    p = os.path.join(root, d)
    if not os.path.isdir(p):
        print('FILE', d); continue
    files = sorted(os.listdir(p))
    print('===', d, 'files=', len(files), files[:25])
    rp = os.path.join(p, 'report.json')
    if not os.path.exists(rp):
        print('  no report.json'); continue
    r = json.load(open(rp, encoding='utf-8'))
    print('  ok=', r.get('ok'), 'inject=', r.get('injection'), 'duration=', r.get('session_duration_s') or r.get('duration_s'))
    info = r.get('dx_app_info') or {}
    print('  dx_app_info keys=', sorted(info.keys()))
    for k in ('source_path','exec_path','source_sha256','exec_sha256','sha256','temp_copy','temp_copy_reason'):
        if k in info: print('   ', k, '=', info[k])
    for k in ('script_path','script_sha256','script_bytes','script_frozen_at','script_mtime'):
        if k in r: print('   ', k, '=', r[k])
    checks = r.get('checks') or []
    if isinstance(checks, dict): checks = [dict(name=k, **(v if isinstance(v,dict) else {'ok':v})) for k,v in checks.items()]
    fails = [c for c in checks if not c.get('ok')]
    print('  checks=', len(checks), 'pass=', len(checks)-len(fails), 'fail=', len(fails))
    for c in fails: print('    FAIL', c.get('name'), c.get('detail'))
    for c in checks: print('   ', 'PASS' if c.get('ok') else 'FAIL', c.get('name'), '|', str(c.get('detail'))[:180])
    for k in ('gestures','failed_attempts','metrics','summary','touch','window','record','events'):
        if k in r: print('  ', k, '=', json.dumps(r[k], ensure_ascii=False)[:600])