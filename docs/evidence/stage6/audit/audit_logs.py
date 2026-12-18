import json, os
base = r'D:\dsh projects\droid-extend\tools\tmp\stage6-touch\evidence'
keys = ['触摸', '认证', '旧版', 'toggle', '会话已停止', '监听', '编码器']
for run in ['run1-record','run2-win32','run3-strict','run4-toggle','run5-disconnect']:
    d = os.path.join(base, run)
    r = json.load(open(os.path.join(d, 'report.json'), encoding='utf-8'))
    print('=====', run)
    s = json.loads(open(os.path.join(d, 'session_summary.json'), encoding='utf-8').read())
    print('  session_summary keys=', sorted(s.keys()))
    print('  session_summary touch=', json.dumps(s.get('touch'), ensure_ascii=False)[:1500])
    print('  session events=', json.dumps(s.get('events'), ensure_ascii=False)[:800])
    print('  session summary logs (%d):' % len(s.get('logs') or []))
    for line in (s.get('logs') or []): print('   ', line)
    print('  stdout lines (%d) filtered:' % len(open(os.path.join(d,'session_stdout.txt'),encoding='utf-8',errors='replace').read().splitlines()))
    for line in open(os.path.join(d,'session_stdout.txt'),encoding='utf-8',errors='replace').read().splitlines():
        if any(x in line for x in keys): print('   OUT', line[:300])
    print('  stderr lines:', open(os.path.join(d,'session_stderr.txt'),encoding='utf-8',errors='replace').read()[:800])
    print('  window_stdout:', open(os.path.join(d,'window_stdout.txt'),encoding='utf-8',errors='replace').read()[:500])
    print('  window_stderr:', open(os.path.join(d,'window_stderr.txt'),encoding='utf-8',errors='replace').read()[:500])
    adb = open(os.path.join(d,'adb_log.jsonl'),encoding='utf-8',errors='replace').read().splitlines()
    print('  adb_log lines=', len(adb), 'last=', adb[-3:] if adb else '')
    # report key log fields
    for k in ('logs','session_logs','stdout_filtered'):
        if r.get(k): print('  report', k, '=', json.dumps(r[k], ensure_ascii=False)[:600])