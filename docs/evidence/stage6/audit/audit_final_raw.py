import json, os, sys, hashlib, math, glob, shutil
root = r'D:\dsh projects\droid-extend'
ev = os.path.join(root, 'tools', 'tmp', 'stage6-touch', 'evidence')
sys.path.insert(0, os.path.join(root, 'tools', 'tmp', 'stage6-touch'))
import old_reference as old
import e2e_touch as e2e

CAND = 'd9875156fa8f3a642ea14b33d56e880bf4e82f8df8b5822e7869e63d916c9fb3'
def sha(p):
    h = hashlib.sha256()
    with open(p, 'rb') as f:
        for b in iter(lambda: f.read(1<<20), b''): h.update(b)
    return h.hexdigest()
print('current e2e sha', sha(os.path.join(root, 'tools', 'tmp', 'stage6-touch', 'e2e_touch.py')))
print('candidate exe sha', sha(os.path.join(root, 'rust', 'target', 'debug', 'dx-app.exe')))
def read_records(p):
    out = []
    if os.path.exists(p):
        for line in open(p, encoding='utf-8'):
            line = line.strip()
            if line: out.append(json.loads(line))
    return out
def read_events(p):
    out = []
    if os.path.exists(p):
        for line in open(p, encoding='utf-8'):
            line = line.strip()
            if line: out.append(json.loads(line))
    return out
def check_consistent(name, r, problems):
    if not r.get('ok'): problems.append(name + ': report ok is not True')
    info = r.get('dx_app_info') or {}
    if info.get('sha256') != CAND: problems.append(name + ': source sha mismatch ' + str(info.get('sha256')))
    if info.get('exec_sha256') != CAND: problems.append(name + ': exec sha mismatch ' + str(info.get('exec_sha256')))
    if r.get('script_sha256') != sha(os.path.join(root, 'tools', 'tmp', 'stage6-touch', 'e2e_touch.py')): problems.append(name + ': script sha mismatch')
    for c in r.get('checks', []):
        if not c.get('ok'): problems.append(name + ': check fail ' + str(c.get('name')))
    rc = r.get('record_count', 0); ec = r.get('event_count', 0)
    rd = r.get('paths', {}).get('record'); ed = r.get('paths', {}).get('events')
    if rd and os.path.exists(rd) and rc != len(read_records(rd)): problems.append(f'{name}: record_count {rc} vs raw {len(read_records(rd))}')
    if ed and os.path.exists(ed) and ec != len(read_events(ed)): problems.append(f'{name}: event_count {ec} vs raw {len(read_events(ed))}')

for run in ['run1-record','run2-win32','run3-strict','run4-toggle','run5-disconnect']:
    d = os.path.join(ev, run)
    r = json.load(open(os.path.join(d, 'report.json'), encoding='utf-8'))
    probs = []
    check_consistent(run, r, probs)
    print('=====', run, 'ok=', r.get('ok'), 'inject=', r.get('inject'), 'checks=', len(r.get('checks', [])), 'rc=', r.get('session_rc'), 'record_count=', r.get('record_count'), 'event_count=', r.get('event_count'))
    print('  info:', r.get('dx_app_info', {}).get('sha256'), 'exec=', r.get('dx_app_info', {}).get('exec_sha256'), 'temp=', r.get('dx_app_info', {}).get('temp_copy'), 'script_sha=', r.get('script_sha256'))
    print('  problems:', probs if probs else 'NONE')
    # recompute gesture expectations from raw device xy via old_reference + cover geometry
    geom = r.get('view_geometry'); desk = r.get('desktop')
    rect = r.get('rect')
    if rect is None: rect = {'left':300,'top':200,'width':900,'height':500}
    if not isinstance(rect, dict): rect = r.get('rect')
    print('  rect=', rect, 'desktop=', desk, 'geom=', geom)
    allmatch = True
    for g in r.get('gestures', []):
        tx, ty = g.get('device_xy', [0,0])
        exp = e2e.expected_for_tap_xy(rect, desk, geom, tx, ty) if geom else None
        gd_tick = g.get('expected_tick'); gd_scr = g.get('expected_screen')
        okx = exp and gd_tick == exp['tick'] and [round(v,4) for v in gd_scr] == [round(v,4) for v in exp['screen']]
        if not okx: allmatch = False; print('   GESTURE MISMATCH', g.get('name'), gd_tick, gd_scr, 'vs independent', exp)
    print('  gesture expectation recompute all match=', allmatch)
    # raw events summary
    events = read_events(os.path.join(d, 'events.jsonl'))
    kinds = {}
    for e in events: kinds[e.get('event') or e.get('kind') or e.get('type')] = kinds.get(e.get('event') or e.get('kind') or e.get('type'), 0) + 1
    print('  raw events=', len(events), kinds)
    # raw record summary
    recs = read_records(os.path.join(d, 'record.jsonl'))
    flags = [rec.get('flags', rec.get('action')) for rec in recs]
    print('  raw records=', len(recs), 'tail flags=', [hex(x) if isinstance(x,int) else x for x in flags[-8:]])
    # independent match_gesture_sequence for record runs
    if recs:
        # normalize as list of dicts expected by e2e helper? check what read_records returns vs e2e match
        try:
            # for run4 only pre-toggle gestures are expected in the record
            import copy
            gs = r.get('gestures', [])
            if run == 'run4-toggle': gs = [g for g in gs if g.get('phase') == 'before_toggle']
            if run == 'run5-disconnect':
                recs2 = recs[:60] if len(recs) > 60 else recs
                print('  e2e.match_gesture_sequence (first 60) ->', e2e.match_gesture_sequence(recs2, gs))
            else:
                print('  e2e.match_gesture_sequence ->', e2e.match_gesture_sequence(recs, gs))
        except Exception as ex:
            print('  match err', ex)
    summary = r.get('summary') or {}
    touch = summary.get('touch') or {}
    print('  summary touch keys=', sorted(touch.keys()))
    print('  summary touch=', {k: touch.get(k) for k in ('enabled','active','port','auth','clients','events','received','merged','double_clicks','rejected_auth','legacy_clients','authenticated_clients','notices','active_client')})
    logs = (r.get('logs') or {})
    print('  report logs keys=', list(logs.keys()) if isinstance(logs, dict) else type(logs))
    print('  hold_force_stop=', json.dumps(r.get('hold_force_stop'), ensure_ascii=False)[:500] if r.get('hold_force_stop') else None)
    print('  cursor=', r.get('cursor'))
    print('  session_duration_s=', r.get('session_duration_s'), 'elapsed_ms=', summary.get('elapsed_ms'))

for name in ['loopback_check','touch_20261219_024452']:
    p = os.path.join(ev, name, 'loopback_report.json')
    r = json.load(open(p, encoding='utf-8'))
    print('=====', name, 'keys=', sorted(r.keys()))
    print('  ok=', r.get('ok'), 'checks=', [(c.get('name'), c.get('ok')) for c in r.get('checks', [])])
    print('  record_count=', r.get('record_count'), 'oracle_count=', r.get('oracle_count'), 'multi=', r.get('multi_finger_real_device'))
    print('  script_sha256=', r.get('script_sha256'), 'dx_app_info=', r.get('dx_app_info'))
    lr = read_records(os.path.join(ev, name, 'loopback_record.jsonl'))
    print('  raw loopback_record=', len(lr))
# failed attempts / other dirs
fa = os.path.join(ev, 'failed_attempts')
print('failed_attempts exists=', os.path.exists(fa), os.listdir(fa) if os.path.exists(fa) else '')
for p in glob.glob(os.path.join(ev, 'failed_attempts', '*', 'report.json')):
    r = json.load(open(p, encoding='utf-8'))
    fails = [c.get('name') for c in r.get('checks', []) if not c.get('ok')]
    print(' failed attempt', os.path.basename(os.path.dirname(p)), 'ok=', r.get('ok'), 'fails=', fails, 'sha=', (r.get('dx_app_info') or {}).get('sha256'))
# top-level evidence files
for f in sorted(os.listdir(ev)):
    p = os.path.join(ev, f)
    if os.path.isfile(p): print('TOP FILE', f, os.path.getsize(p))
# check any other dirs with report
for p in glob.glob(os.path.join(ev, '**', 'report.json'), recursive=True):
    r = json.load(open(p, encoding='utf-8'))
    print('REPORT', os.path.relpath(p, ev), 'ok=', r.get('ok'), 'sha=', (r.get('dx_app_info') or {}).get('sha256'), 'script=', r.get('script_sha256'), 'mtime=', os.path.getmtime(p))