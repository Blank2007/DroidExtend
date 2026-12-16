import json, subprocess, sys, time, os
BASE = r'D:/probe_test/stage3_real'
DX = BASE + '/dx-app.exe'
FAKE = BASE + '/fake_phone.py'
REPLAY = BASE + '/replay-1080p60-4s.h264'
def start_dx(name, dx_args, dx_dur):
    out_json = f'{BASE}/{name}-summary.json'; dx_log = f'{BASE}/{name}-dx.log'; dx_err = f'{BASE}/{name}-dx.err'
    po = open(out_json,'wb'); pe = open(dx_err,'wb')
    cmd = [DX,'session','run','--replay',REPLAY,'--port','27183','--duration',str(dx_dur),'--json','--quiet','--no-keep-link','--log',dx_log] + dx_args
    p = subprocess.Popen(cmd, cwd=BASE, stdout=po, stderr=pe)
    return dict(p=p, po=po, pe=pe, out_json=out_json, dx_log=dx_log, dx_err=dx_err)
def start_fake(tag, fake_args, fake_dur, delay=0.0):
    time.sleep(delay)
    out = f'{BASE}/{tag}-phone.json'; so = f'{BASE}/{tag}-phone.stdout'; se = f'{BASE}/{tag}-phone.err'
    fo = open(so,'wb'); fe = open(se,'wb')
    cmd = [sys.executable, FAKE, '--port','27183','--duration',str(fake_dur),'--out',out] + fake_args
    fp = subprocess.Popen(cmd, cwd=BASE, stdout=fo, stderr=fe)
    return dict(p=fp, fo=fo, fe=fe, out=out)
def finish_dx(d, dx_dur):
    try: rc = d['p'].wait(timeout=dx_dur+25)
    except subprocess.TimeoutExpired: d['p'].kill(); rc='TIMEOUT'
    d['po'].close(); d['pe'].close()
    s=None
    try: s=json.load(open(d['out_json'],encoding='utf-8'))
    except Exception as e: s={'parse_error':str(e),'raw':open(d['out_json'],encoding='utf-8',errors='replace').read()[:600]}
    return rc, s
def finish_fake(f, fake_dur):
    try: rc = f['p'].wait(timeout=fake_dur+15)
    except subprocess.TimeoutExpired: f['p'].kill(); rc='TIMEOUT'
    f['fo'].close(); f['fe'].close()
    ph=None
    try: ph=json.load(open(f['out'],encoding='utf-8'))
    except Exception as e: ph={'parse_error':str(e)}
    return rc, ph
def case(name, dx_args, fake_args, dx_dur, fake_dur, start_delay=0.8):
    d = start_dx(name, dx_args, dx_dur)
    f = start_fake(name, fake_args, fake_dur, delay=start_delay)
    rc2, ph = finish_fake(f, fake_dur)
    rc1, s = finish_dx(d, dx_dur)
    res = dict(name=name, dx_rc=rc1, fake_rc=rc2, summary=s, phone=ph)
    json.dump(res, open(f'{BASE}/{name}-combined.json','w',encoding='utf-8'), ensure_ascii=False, indent=2)
    return res
def brief(r):
    s=r.get('summary') or {}; p=r.get('phone') or {}
    if not isinstance(s,dict): s={}
    if not isinstance(p,dict): p={}
    return dict(name=r['name'], dx_rc=r['dx_rc'], fake_rc=r.get('fake_rc'), ok=s.get('ok'), state=s.get('state'), dur=s.get('elapsed_ms'), frames_sent=s.get('frames_sent'), bytes=s.get('bytes_sent'), clients=s.get('clients_total'), reconnects=s.get('reconnects'), recoveries=s.get('recoveries'), slow=s.get('slow'), dropped=s.get('dropped'), warnings=s.get('warnings'), stop=s.get('stop'), header=p.get('header'), p_frames=p.get('frames'), p_kf=p.get('keyframes'), p_bytes=p.get('bytes'), p_closed=p.get('closed_by_peer'), p_errors=p.get('errors'), link=s.get('link'), last_stats=s.get('client'), logs=(s.get('logs') or [])[:40])
def main():
    results=[]
    def add(r):
        b=brief(r); results.append(b); json.dump(results, open(BASE+'/fake-matrix-results.json','w',encoding='utf-8'), ensure_ascii=False, indent=2); print(json.dumps(b, ensure_ascii=False), flush=True)
    r=case('normal20', ['--fps','60','--width','1920','--height','1080'], ['--duration','18.5','--hz','120','--stats-interval','0.5'], 20.0, 18.5, 0.8); add(r)
    r=case('latehello', ['--fps','60','--width','1920','--height','1080'], ['--duration','5.5','--hz','120','--late','1.0'], 7.0, 5.5, 0.8); add(r)
    r=case('nohello', ['--fps','60','--width','1920','--height','1080'], ['--duration','5.0','--hz','120','--no-hello','--no-stats'], 6.5, 5.0, 0.8); add(r)
    r=case('latehello22', ['--fps','120','--width','1920','--height','1080'], ['--duration','6.0','--hz','60','--late','2.2'], 7.5, 6.0, 0.8); add(r)
    d=start_dx('reconnect', ['--fps','60','--width','1920','--height','1080'], 11.0)
    f1=start_fake('reconnect-1', ['--duration','2.0','--hz','120'], 2.0, 0.8); rc_a, ph1 = finish_fake(f1, 2.0)
    f2=start_fake('reconnect-2', ['--duration','5.0','--hz','120'], 5.0, 1.0); rc_b, ph2 = finish_fake(f2, 5.0)
    rc1, s = finish_dx(d, 11.0)
    r=dict(name='reconnect', dx_rc=rc1, fake_rc=rc_b, phone=ph2, phone1=ph1, summary=s); json.dump(r, open(BASE+'/reconnect-combined.json','w',encoding='utf-8'), ensure_ascii=False, indent=2); add(r)
    r=case('slowclient', ['--fps','60','--width','1920','--height','1080'], ['--duration','7.0','--hz','120','--no-read-after-header','1.0'], 8.5, 7.0, 0.8); add(r)
    r=case('stall', ['--fps','60','--width','1920','--height','1080','--stall-after','1.5'], ['--duration','8.0','--hz','120'], 9.5, 8.0, 0.8); add(r)
    r=case('die', ['--fps','60','--width','1920','--height','1080','--die-after','1.5'], ['--duration','8.0','--hz','120'], 9.5, 8.0, 0.8); add(r)
    d=start_dx('noclient', ['--fps','60','--width','1920','--height','1080'], 4.0); rc1, s = finish_dx(d, 4.0); r=dict(name='noclient', dx_rc=rc1, summary=s); json.dump(r, open(BASE+'/noclient-combined.json','w',encoding='utf-8'), ensure_ascii=False, indent=2); add(r)
    print('DONE', flush=True)
if __name__ == '__main__': main()