# -*- coding: utf-8 -*-
import os, sys, time, json, re
sys.path.insert(0, r'D:\probe_test\stage11-e2e')
import common11 as c
import harness11 as h

OUT = r'D:\probe_test\stage13\toggle-probe'
os.makedirs(OUT, exist_ok=True)
DATA = r'D:\probe_test\stage11-e2e\staging\data-probe-toggle'

def log(m): print('[%s] %s' % (time.strftime('%H:%M:%S'), m), flush=True)

def logcat(tag):
    rc, out = h.adb('logcat', '-d', '-v', 'time', '-s', 'DroidExtend:I', 'DroidExtend:W', 'DroidExtend:E', timeout=20)
    p = os.path.join(OUT, tag + '.log')
    with open(p, 'w', encoding='utf-8', errors='replace') as f: f.write(out)
    return out

def tap(px, py, wait=1.3):
    h.adb('shell', 'input tap %d %d' % (px, py))
    time.sleep(wait)

def snapshot_state(tag):
    st = {'t': time.strftime('%H:%M:%S'), 'cursor': h.cursor_pos(), 'events': h.safe_events(), 'log': c.readlog(DATA)}
    c.write_json(os.path.join(OUT, tag + '.json'), st)
    return st

log('ensure adb'); h.ensure_adb()
log('device: %s' % (h.device_status(),))
c.ensure_stage(os.path.join(c.HOST_ROOT, 'dist', 'dx-app-3.1.0.exe'), log=log)
c.prepare_data_dir(DATA, {'mode':'mirror','fps':60,'touch':True,'check_updates':False,'autostart':False,'auto_stream':False,'close_action':'quit'})
proc = c.launch_gui(DATA, c=None) if False else c.launch_gui(DATA)
hwnd = c.find_window(timeout=20, pid=proc.pid)
log('hwnd=%s proc=%s' % (hwnd, proc.pid))
h.activate(hwnd); time.sleep(0.8)
safe_proc, safe_ready = h.start_safe_target(log)
log('safe_ready=%s' % safe_ready)
try:
    h.clk(hwnd, 1089, 281, 0.8)
    pat, _ = c.wait_log(DATA, [r'first frame rendered', r'投屏失败', r'启动失败', r'连接失败'], timeout=55, since=0)
    log('first_frame=%s' % pat)
    c.wait_log(DATA, [r'触摸通道已连接'], timeout=10)
    time.sleep(1.0)
    # open settings -> device page
    h.clk(hwnd, 1288, 66, 1.0); h.clk(hwnd, 75, 258, 1.0)
    log('opened device page; settings touch=%s' % h.read_settings(DATA).get('touch'))
    # baseline tap
    h.adb('logcat', '-c')
    logcat('01_before_baseline')
    tap(2500, 1000, 1.5)
    log('baseline cursor=%s' % (h.cursor_pos(),))
    log('baseline events=%s' % (h.safe_events()[-2:],))
    logcat('02_after_baseline')
    # toggle OFF
    h.clk(hwnd, 391, 273, 1.6)
    log('after off settings touch=%s log_tail=%s' % (h.read_settings(DATA).get('touch'), c.readlog(DATA).splitlines()[-4:]))
    logcat('03_after_off')
    # tap while off
    tap(2500, 1000, 1.6)
    log('after tap-while-off cursor=%s' % (h.cursor_pos(),))
    logcat('04_after_tap_while_off')
    # toggle ON
    before = len(c.readlog(DATA))
    h.clk(hwnd, 391, 273, 1.6)
    log('after on settings touch=%s log_tail=%s' % (h.read_settings(DATA).get('touch'), c.readlog(DATA)[before:].splitlines()))
    logcat('05_after_on')
    # warm-up tap
    tap(2500, 1000, 0.8)
    log('after warmup cursor=%s events=%s' % (h.cursor_pos(), h.safe_events()[-2:]))
    logcat('06_after_warmup')
    c.wait_log(DATA, [r'触摸通道已连接'], timeout=12, since=before)
    time.sleep(0.8)
    log('before formal: log_tail=%s' % (c.readlog(DATA)[before:].splitlines(),))
    logcat('07_before_formal')
    n0 = len(h.safe_events())
    tap(2500, 1000, 1.5)
    cur = h.cursor_pos(); evs = h.safe_events()[n0:]
    log('after formal cursor=%s events=%s' % (cur, evs))
    logcat('08_after_formal')
    log('log since before: %s' % (c.readlog(DATA)[before:].splitlines(),))
    # another tap 2s later
    n1 = len(h.safe_events())
    tap(2500, 1000, 1.5)
    log('after tap2 cursor=%s events=%s' % (h.cursor_pos(), h.safe_events()[n1:]))
    logcat('09_after_tap2')
    snapshot_state('10_final')
finally:
    try:
        import subprocess
        subprocess.run(['taskkill','/F','/PID',str(proc.pid),'/T'], timeout=10)
    except Exception: pass
    try:
        safe_proc.terminate()
    except Exception: pass
    log('done')
