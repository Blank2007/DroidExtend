# -*- coding: utf-8 -*-
import os, sys, time, json, re, ctypes, subprocess
sys.path.insert(0, r'D:\probe_test\stage11-e2e')
import common11 as c
from PIL import Image, ImageGrab
ADB_TMP = os.path.join(c.STAGE_DIR, 'tools', 'tmp')
os.makedirs(ADB_TMP, exist_ok=True)
ADB_ENV = dict(os.environ); ADB_ENV['TEMP'] = ADB_TMP; ADB_ENV['TMP'] = ADB_TMP
RUN_KEY = r'HKCU\Software\Microsoft\Windows\CurrentVersion\Run'
SAFE_EXE = os.path.join(c.E2E_DIR, 'safe_target11.py')
SAFE_EVENTS = os.path.join(c.E2E_DIR, 'evidence', 'real-device', 'safe-events.jsonl')
def adb(*args, timeout=40):
    p = subprocess.run([c.ADB, '-s', c.SERIAL] + list(args), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=timeout, env=ADB_ENV)
    return p.returncode, p.stdout.decode('utf-8', errors='replace').strip()
def ensure_adb(log=print):
    rc, out = adb('devices')
    if c.SERIAL in out and 'device' in out:
        log('adb already up: ' + out.replace('\n', ' | '))
        return True
    # adb start-server daemonizes and fails to open <TEMP>\\adb.log with
    # "Permission denied" in this session; a foreground "nodaemon server"
    # child works and serves the same tcp:5037 port.  DroidExtend kills the
    # server when it exits, so each phase restarts it here if needed.
    rc, out = adb('start-server')
    log('adb start-server rc=%s %s' % (rc, out[:160]))
    if not (c.SERIAL in adb('devices')[1]):
        log('starting adb nodaemon server')
        subprocess.Popen([c.ADB, '-L', 'tcp:5037', 'nodaemon', 'server'],
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=ADB_ENV,
                         creationflags=0x08000000)
    for _ in range(20):
        rc, out = adb('devices')
        if c.SERIAL in out and 'device' in out:
            break
        time.sleep(0.8)
    log('adb devices: ' + out.replace('\n', ' | '))
    return c.SERIAL in out
def device_status(log=print):
    st = {}
    rc, out = adb('shell', 'dumpsys', 'user'); st['user'] = [l.strip() for l in out.splitlines() if 'State:' in l][:4]
    rc, out = adb('shell', 'dumpsys', 'power'); st['power'] = [l.strip() for l in out.splitlines() if 'mWakefulness=' in l][:2]
    rc, out = adb('shell', 'dumpsys', 'package', 'com.droidextend'); st['pkg'] = [l.strip() for l in out.splitlines() if 'versionCode=' in l or 'versionName=' in l][:3]
    rc, out = adb('shell', 'wm', 'size'); st['wm_size'] = out
    rc, out = adb('shell', 'dumpsys', 'window'); st['keyguard'] = [l.strip() for l in out.splitlines() if 'isKeyguardShowing' in l][:2]
    log('device: %s | %s | %s | %s' % (st['user'], st['power'], st['pkg'], st['keyguard']))
    return st
def ensure_unlocked(log=print):
    for i in range(8):
        rc, out = adb('shell', 'dumpsys', 'window | grep isKeyguardShowing')
        if 'isKeyguardShowing=false' in out:
            log('keyguard already off')
            return True
        adb('shell', 'input', 'keyevent', 'KEYCODE_WAKEUP'); adb('shell', 'wm', 'dismiss-keyguard'); time.sleep(0.6)
        adb('shell', 'input', 'swipe', '800', '1400', '800', '400', '200'); time.sleep(0.6)
    rc, out = adb('shell', 'dumpsys', 'window | grep isKeyguardShowing')
    log('unlock final: ' + out)
    return 'isKeyguardShowing=false' in out
def find_pid_window(pid, timeout=20):
    t0 = time.time()
    while time.time() - t0 < timeout:
        best = 0; bestarea = 0
        for h in c._pid_windows(pid):
            r = c.rect(h); area = (r[2]-r[0])*(r[3]-r[1])
            if area > bestarea and area > 400*300: best = h; bestarea = area
        if best: return best
        time.sleep(0.2)
    return 0
def activate(h):
    u = c.user32
    for _ in range(3):
        c.top(h); time.sleep(0.35)
        if u.GetForegroundWindow() != h:
            u.keybd_event(0x12, 0, 0, 0); time.sleep(0.05); u.keybd_event(0x12, 0, 2, 0); time.sleep(0.2); c.top(h); time.sleep(0.25)
        if u.GetForegroundWindow() == h:
            return True
    return u.GetForegroundWindow() == h
def clk(h, x, y, wait=1.2):
    act = activate(h)
    l, t, _, _ = c.rect(h)
    c.user32.SetCursorPos(int(l+x), int(t+y)); time.sleep(0.3)
    c.user32.mouse_event(2, 0, 0, 0, 0); time.sleep(0.1); c.user32.mouse_event(4, 0, 0, 0, 0)
    time.sleep(wait)
    return act
def cursor_pos():
    class P(ctypes.Structure): _fields_ = [('x', ctypes.c_long), ('y', ctypes.c_long)]
    p = P(); c.user32.GetCursorPos(ctypes.byref(p)); return [p.x, p.y]
def snap(h, outdir, name):
    p = os.path.join(outdir, name); c.shot(h, p); time.sleep(0.35)
    info = {'path': p, 'bytes': os.path.getsize(p) if os.path.isfile(p) else 0, 'sha256': c.sha256_file(p) if os.path.isfile(p) else None}
    try:
        im = Image.open(p).convert('RGB'); ext = im.getextrema(); info['size'] = list(im.size); info['nonblank'] = any(hi > 8 for lo, hi in ext)
    except Exception as e:
        info['image_error'] = str(e); info['nonblank'] = False
    return info
def full_screen_shot(outdir, name):
    p = os.path.join(outdir, name); ImageGrab.grab().save(p)
    return {'path': p, 'bytes': os.path.getsize(p), 'sha256': c.sha256_file(p), 'size': list(Image.open(p).size)}
def phone_screencap(outdir, name):
    p = os.path.join(outdir, name)
    with open(p, 'wb') as f:
        r = subprocess.run([c.ADB, '-s', c.SERIAL, 'exec-out', 'screencap', '-p'], stdout=f, stderr=subprocess.PIPE, timeout=30, env=ADB_ENV)
    im = Image.open(p).convert('RGB')
    ext = im.getextrema()
    return {'path': p, 'bytes': os.path.getsize(p), 'sha256': c.sha256_file(p), 'size': list(im.size), 'nonblank': any(hi > 8 for lo, hi in ext)}
def green_bbox(path):
    im = Image.open(path).convert('RGB')
    w, h = im.size; px = im.load()
    rows = [0]*h; cols = [0]*w
    for y in range(h):
        for x in range(w):
            r, g, b = px[x, y]
            if g > 140 and r < 90 and b < 130 and g > r + 60 and g > b + 40:
                rows[y] += 1; cols[x] += 1
    ys = [y for y in range(h) if rows[y] >= 200]
    xs = [x for x in range(w) if cols[x] >= 200]
    if not xs or not ys: return None
    return {'left': xs[0], 'top': ys[0], 'right': xs[-1], 'bottom': ys[-1], 'width': xs[-1]-xs[0]+1, 'height': ys[-1]-ys[0]+1}
def expected_green_bbox(phone_size, desktop=(2560,1600), safe=(1700,180,760,1080)):
    pw, ph = phone_size; dw, dh = desktop; sx, sy, sw, sh = safe
    scale = min(pw/float(dw), ph/float(dh)); cw = dw*scale; ch = dh*scale; bar = (ph-ch)/2.0; x0 = (pw-cw)/2.0
    return {'left': x0 + sx*scale, 'top': bar + sy*scale, 'right': x0 + (sx+sw)*scale, 'bottom': bar + (sy+sh)*scale, 'width': sw*scale, 'height': sh*scale, 'scale': scale, 'bar': bar}
def safe_events(path=SAFE_EVENTS):
    out = []
    if os.path.isfile(path):
        for ln in open(path, encoding='utf-8'):
            ln = ln.strip()
            if ln:
                try: out.append(json.loads(ln))
                except Exception: pass
    return out
def start_safe_target(log=print):
    for p in (SAFE_EVENTS, SAFE_EVENTS + '.ready'):
        try:
            if os.path.isfile(p): os.remove(p)
        except OSError: pass
    proc = subprocess.Popen([sys.executable, SAFE_EXE, SAFE_EVENTS])
    for _ in range(50):
        if os.path.isfile(SAFE_EVENTS + '.ready'): break
        time.sleep(0.2)
    ready = open(SAFE_EVENTS + '.ready').read() if os.path.isfile(SAFE_EVENTS + '.ready') else None
    log('safe target ready=%s' % ready)
    return proc, ready
def read_settings(data_dir):
    try:
        with open(os.path.join(data_dir, 'settings.json'), encoding='utf-8') as f: return json.load(f)
    except Exception as e: return {'_error': str(e)}
def wait_for(pred, timeout=15, interval=0.4):
    t0 = time.time()
    while time.time() - t0 < timeout:
        if pred(): return True, round(time.time()-t0, 2)
        time.sleep(interval)
    return False, round(time.time()-t0, 2)
def dec(b):
    if b is None: return ''
    for enc in ('utf-8', 'gbk', 'mbcs', 'latin1'):
        try: return b.decode(enc)
        except Exception: pass
    return repr(b)
def run_cmd(args, timeout=30):
    try:
        p = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=timeout)
        return {'args': args, 'rc': p.returncode, 'out': dec(p.stdout), 'err': dec(p.stderr)}
    except Exception as e:
        return {'args': args, 'rc': -1, 'out': '', 'err': '%s: %s' % (type(e).__name__, e)}
def parse_run(out):
    vals = {}
    for line in out.splitlines():
        if not line.startswith('    '): continue
        parts = re.split(r'\s{2,}', line.strip())
        if len(parts) >= 3 and parts[1].upper().startswith('REG_'):
            vals[parts[0]] = {'type': parts[1], 'data': '  '.join(parts[2:]).strip()}
    return vals
def reg_droid():
    r = run_cmd(['reg', 'query', RUN_KEY, '/v', 'DroidExtend'])
    if r['rc'] != 0: return None
    return parse_run(r['out']).get('DroidExtend')
def task_query():
    r = run_cmd(['schtasks', '/Query', '/TN', 'DroidExtend', '/FO', 'LIST', '/V'])
    return r['rc'] == 0, r
def registry_snapshot():
    rq = run_cmd(['reg', 'query', RUN_KEY])
    ex, st = task_query()
    return {'at': c.now_iso(), 'run_values': parse_run(rq['out']), 'droid_run': reg_droid(), 'schtasks_exists': ex, 'schtasks_out': st['out'][-3000:], 'schtasks_rc': st['rc']}
def launch(data_dir, extra=None, implicit=True):
    return c.launch_gui(data_dir, extra=extra, implicit=implicit)
def start_stream_and_wait(data_dir, hwnd, log=print, timeout=45):
    clk(hwnd, 1089, 281, 0.8)
    pat, text = c.wait_log(data_dir, [r'first frame rendered', r'投屏失败', r'开始失败', r'启动失败', r'连接失败'], timeout=timeout, since=0)
    log('start -> pattern=%r' % pat)
    return pat, text
def stop_stream(data_dir, hwnd, log=print, timeout=20):
    ok, txt = c.stop_stream_click(hwnd, data_dir, log=log, timeout=timeout)
    return ok, txt
def log_lines(text, keys):
    return [l for l in text.splitlines() if any(k in l for k in keys)]
def perf_from_logcat():
    rc, out = adb('logcat', '-d', '-t', '800')
    lines = [l for l in out.splitlines() if 'perf fps=' in l or 'first frame rendered' in l or 'dropped to keyframe' in l]
    return lines, c.parse_perf_lines([l for l in lines if 'perf fps=' in l])
def write_json(path, obj): c.write_json(path, obj)
def now_iso(): return c.now_iso()