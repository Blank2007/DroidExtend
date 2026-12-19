# -*- coding: utf-8 -*-
import os, sys, time, json, re, subprocess
sys.path.insert(0, r'D:\probe_test\stage11-e2e')
import common11 as c
import harness11 as h

OUT = r'D:\probe_test\stage13\toggle-loop'
os.makedirs(OUT, exist_ok=True)
DATA = r'D:\probe_test\stage11-e2e\staging\data-probe-toggle-loop'

def log(m): print('[%s] %s' % (time.strftime('%H:%M:%S'), m), flush=True)

def phone_touch_lines():
    rc, out = h.adb('logcat', '-d', '-t', '4000', timeout=30)
    keep = []
    for l in out.splitlines():
        if ('touch action=' in l) or ('input channel connected' in l) or ('input write failed' in l) or ('input channel closed' in l):
            keep.append(l.strip())
    return keep[-40:]

def tap(px, py, wait=1.3):
    h.adb('shell', 'input tap %d %d' % (px, py))
    time.sleep(wait)

def p2d(px, py):
    cw, ch, bar = 3200.0, 2000.0, 68.0
    nx = px / cw; ny = (py - bar) / ch
    return round(nx * 2559), round(ny * 1599)

def wait_ev(n0, exp, timeout=3.0):
    t0 = time.time()
    while time.time() - t0 < timeout:
        for e in h.safe_events()[n0:]:
            if e.get('event') != 'click': continue
            if abs(e['screen_x'] - exp[0]) <= 14 and abs(e['screen_y'] - exp[1]) <= 14:
                return e
        time.sleep(0.15)
    return None

log('ensure adb'); h.ensure_adb()
log('device: %s' % (h.device_status(),))
c.ensure_stage(os.path.join(c.HOST_ROOT, 'dist', 'dx-app-3.1.0.exe'), log=log)
c.prepare_data_dir(DATA, {'mode':'mirror','fps':60,'touch':True,'check_updates':False,'autostart':False,'auto_stream':False,'close_action':'quit'})
proc = c.launch_gui(DATA)
hwnd = c.find_window(timeout=20, pid=proc.pid)
log('hwnd=%s proc=%s' % (hwnd, proc.pid))
h.activate(hwnd); time.sleep(0.8)
safe_proc, safe_ready = h.start_safe_target(log)
results = []
try:
    h.clk(hwnd, 1089, 281, 0.8)
    pat, _ = c.wait_log(DATA, [r'first frame rendered', r'投屏失败', r'启动失败', r'连接失败'], timeout=55, since=0)
    log('first_frame=%s' % pat)
    c.wait_log(DATA, [r'触摸通道已连接'], timeout=10)
    time.sleep(1.0)
    h.clk(hwnd, 1288, 66, 1.0); h.clk(hwnd, 75, 258, 1.0)
    h.adb('logcat', '-c')
    pts = [(2500, 1000), (2300, 640), (2750, 1240), (2500, 1000), (2600, 900), (2400, 1100), (2200, 800), (2500, 1000)]
    for cyc, (px, py) in enumerate(pts, 1):
        rec = {'cycle': cyc, 'pt': [px, py]}
        exp = p2d(px, py); rec['exp'] = exp
        n0 = len(h.safe_events()); tap(px, py, 1.2)
        ev = wait_ev(n0, exp, 2.0); rec['pre_cursor'] = h.cursor_pos(); rec['pre_ev'] = ev
        before = len(c.readlog(DATA)); h.clk(hwnd, 391, 273, 1.6)
        rec['off_settings'] = h.read_settings(DATA).get('touch'); rec['off_log'] = [l for l in c.readlog(DATA)[before:].splitlines() if '触' in l]
        tap(px, py, 1.4); rec['off_cursor_after'] = h.cursor_pos()
        before = len(c.readlog(DATA)); h.clk(hwnd, 391, 273, 1.6)
        rec['on_settings'] = h.read_settings(DATA).get('touch'); rec['on_log'] = [l for l in c.readlog(DATA)[before:].splitlines() if '触' in l]
        rec['pre_warm_cursor'] = h.cursor_pos()
        tap(px, py, 0.8); rec['warm_cursor'] = h.cursor_pos()
        c.wait_log(DATA, [r'触摸通道已连接'], timeout=12, since=before)
        time.sleep(0.8)
        rec['post_connect_cursor'] = h.cursor_pos()
        rec['touch_lines_before_formal'] = phone_touch_lines()
        n0 = len(h.safe_events()); tap(px, py, 1.3)
        ev = wait_ev(n0, exp, 3.0); cur = h.cursor_pos()
        rec['formal_ev'] = ev; rec['formal_cursor'] = cur
        rec['formal_ok'] = bool(ev is not None and abs(cur[0]-exp[0]) <= 10 and abs(cur[1]-exp[1]) <= 10)
        rec['touch_lines_after_formal'] = phone_touch_lines()[-12:]
        n0 = len(h.safe_events()); tap(px, py, 1.0)
        rec['second_ev'] = wait_ev(n0, exp, 2.0); rec['second_cursor'] = h.cursor_pos()
        rec['log_since_on'] = [l for l in c.readlog(DATA)[before:].splitlines() if '触' in l or '已连接' in l]
        log('cycle %d pt=%s exp=%s formal_ok=%s cur=%s ev=%s' % (cyc, (px,py), exp, rec['formal_ok'], cur, (ev or {}).get('screen_x')))
        results.append(rec)
        c.write_json(os.path.join(OUT, 'loop.json'), results)
    log('ALL DONE: %d/%d' % (sum(1 for r in results if r['formal_ok']), len(results)))
finally:
    c.write_json(os.path.join(OUT, 'loop.json'), results)
    try: subprocess.run(['taskkill','/F','/PID',str(proc.pid),'/T'], timeout=10)
    except Exception: pass
    try: safe_proc.terminate()
    except Exception: pass
    log('done')
