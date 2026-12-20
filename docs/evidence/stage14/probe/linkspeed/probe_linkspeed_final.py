import os, sys, time, json, re
sys.path.insert(0, r'D:\probe_test\stage11-e2e')
import common11 as c, harness11 as h
OUT = r'D:\probe_test\stage14\linkspeed-probe-final'
os.makedirs(OUT, exist_ok=True)
DATA = r'D:\probe_test\stage14\data-linkspeed-final'
CHECKS = {}
def check(name, ok, detail=None):
    CHECKS[name] = bool(ok); print(('PASS ' if ok else 'FAIL ') + name + ((' | ' + str(detail)) if detail is not None else ''), flush=True)
def main():
    adb_ok = h.ensure_adb(); check('adb_up', adb_ok)
    if adb_ok: h.ensure_unlocked()
    c.ensure_stage(r'D:\dsh projects\droid-extend\dist\dx-app-3.2.0.exe')
    sha = c.sha256_file(os.path.join(c.STAGE_DIR, 'DroidExtend.exe')); print('exe', sha, flush=True)
    c.prepare_data_dir(DATA, {'mode':'mirror','fps':60,'touch':False,'close_action':'quit','log_verbose':False,'notify':False,'check_updates':False,'check_prerelease':False,'bitrate_mbps':1000,'language':'zh'})
    proc = c.launch_gui(DATA)
    hwnd = h.find_pid_window(proc.pid, timeout=25); check('window', bool(hwnd), hwnd)
    if not hwnd: proc.kill(); return
    time.sleep(1.5); h.activate(hwnd)
    h.clk(hwnd, 1288, 66, 1.3); h.clk(hwnd, 85, 256, 1.3); h.snap(hwnd, OUT, 'device.png')
    before = len(c.readlog(DATA))
    h.clk(hwnd, 555, 538, 0.5)
    pat, txt = c.wait_log(DATA, [r'链路 .*Mbps|链路测速失败|手机没有回报|手机没有回连|手机上没有 toybox'], timeout=90, since=before)
    time.sleep(1.2)
    log = c.readlog(DATA)[before:]
    lines = [l for l in log.splitlines() if any(k in l for k in ['测速','链路','测量','Mbps','码率','MB/s'])]
    print('\n'.join(lines), flush=True)
    m = re.search(r'链路实测: ([0-9.]+) MB/s = ([0-9.]+) Mbps（手机收到 ([0-9.]+) MB / ([0-9.]+)s）', log)
    check('verified_line', bool(m), m.group(0) if m else None)
    m2 = re.search(r'链路 ([0-9.]+) Mbps（(.+?)）→ 建议码率上限不超过 ([0-9]+) Mbps', log)
    check('verdict_line', bool(m2), m2.group(0) if m2 else None)
    check('cap_downscale_logged', '当前码率上限高于链路可承载，已自动下调到' in log, [l for l in log.splitlines() if '码率上限' in l])
    time.sleep(1.2); h.snap(hwnd, OUT, 'after.png')
    s = h.read_settings(DATA)
    cap = None
    if m2:
        cap = int(m2.group(3))
        check('bitrate_cap_saved', s.get('bitrate_mbps') == cap, {'saved': s.get('bitrate_mbps'), 'cap': cap})
    rc, rev = h.adb('reverse', '--list'); check('reverse_removed', '27199' not in rev, rev.strip())
    gq = c.graceful_quit(proc, hwnd, DATA); check('exit', gq.get('exit_code') == 0, gq)
    res = {'exe_sha256': sha, 'checks': CHECKS, 'match': m.group(0) if m else None, 'verdict': m2.group(0) if m2 else None, 'cap': cap, 'saved_bitrate': s.get('bitrate_mbps')}
    res['pass'] = sum(1 for v in CHECKS.values() if v); res['total'] = len(CHECKS)
    json.dump(res, open(os.path.join(OUT, 'result.json'), 'w', encoding='utf-8'), ensure_ascii=False, indent=2)
    import shutil; shutil.copy2(os.path.join(DATA, 'DroidExtend.log'), os.path.join(OUT, 'DroidExtend.log'))
    print('SUMMARY %d/%d' % (res['pass'], res['total']), flush=True)
if __name__ == '__main__': main()