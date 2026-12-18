import json, os, glob, datetime
base = r'D:\dsh projects\droid-extend\tools\tmp\stage6-touch\evidence'
for d in sorted(glob.glob(os.path.join(base,'run*'))):
    print('='*20, os.path.basename(d))
    for fn in ['report.json']:
        p=os.path.join(d,fn)
        if not os.path.exists(p): print('no report'); continue
        j=json.load(open(p,encoding='utf-8'))
        print('top keys:', sorted(j.keys()))
        for k in ['ok','mode','name','exe','exe_path','exe_sha256','sha256','temp_exe','source_exe','started_at','duration_s','checks','failures','error','limitations','summary','details']:
            if k in j:
                v=j[k]
                s=json.dumps(v,ensure_ascii=False)
                print(f'  {k}: {s[:1200]}')
    for fn in ['session_summary.json']:
        p=os.path.join(d,fn)
        if os.path.exists(p):
            j=json.load(open(p,encoding='utf-8'))
            print(' session_summary: ok=',j.get('ok'),'state=',j.get('state'),'duration=',j.get('duration_requested_ms'),'elapsed=',j.get('elapsed_ms'),'touch=',json.dumps(j.get('touch'),ensure_ascii=False))
            print(' logs:', json.dumps(j.get('logs'),ensure_ascii=False)[:1500])
    for fn in ['window_stdout.txt','desktop.json']:
        p=os.path.join(d,fn)
        if os.path.exists(p): print(' ',fn,':',open(p,encoding='utf-8',errors='replace').read()[:300].replace('\n',' | '))
