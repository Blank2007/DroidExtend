# -*- coding: utf-8 -*-
import os, sys, time, json
sys.path.insert(0, r'D:\probe_test\stage11-e2e')
import common11 as c, harness11 as h
OUT = r'D:\probe_test\stage17\autoexit'
os.makedirs(OUT, exist_ok=True)
LOG = os.path.join(OUT, 'probe.log')
def note(m):
    with open(LOG, 'a', encoding='utf-8') as f: f.write(time.strftime('%H:%M:%S ') + str(m) + '\n')
def adb(*a, **kw):
    return c.adb(list(a), **kw)
def phone_state():
    _, out, _ = adb('shell','dumpsys','activity','activities', timeout=20)
    resumed = [l.strip() for l in out.splitlines() if 'ResumedActivity' in l][:2]
    _, pid, _ = adb('shell','pidof','com.droidextend', timeout=10)
    fg = any('droidextend' in l for l in resumed)
    return fg, pid.strip(), resumed
def logcat_auto():
    _, out, _ = adb('logcat','-d','-t','500', timeout=15)
    return [l.strip() for l in out.splitlines() if 'DroidExtend' in l and ('auto' in l or 'client' in l)]
def tap(x, y, wait=0.8):
    adb('shell','input','tap',str(x),str(y), timeout=10); time.sleep(wait)
def start_phone():
    adb('shell','am','force-stop','com.droidextend', timeout=10); time.sleep(0.4)
    adb('logcat','-c', timeout=10)
    adb('shell','am','start','-n','com.droidextend/.MainActivity', timeout=15); time.sleep(2.5)
def launch_gui(data, tag):
    env = os.environ.copy(); env.pop('DROIDEXTEND_HOME', None)
    env['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS'] = '--remote-debugging-port=9222'
    args = [c.STAGE_EXE, '--no-elevate', '--data-dir', data]
    p = c.subprocess.Popen(args, env=env, cwd=c.STAGE_DIR, stdout=c.subprocess.DEVNULL, stderr=c.subprocess.DEVNULL)
    hwnd = h.find_pid_window(p.pid, timeout=30)
    note('%s hwnd=%s pid=%s' % (tag, hwnd, p.pid))
    return p, hwnd
def wait_fg_off(t0, timeout=14):
    fg, pid, res = phone_state()
    while time.time() - t0 < timeout:
        if not fg: return round(time.time()-t0, 2), pid, res
        time.sleep(0.6)
        fg, pid, res = phone_state()
    return None, pid, res
open(LOG, 'w', encoding='utf-8').close()
data = os.path.join(OUT, 'data')
c.prepare_data_dir(data, {'mode':'mirror','fps':60,'backend':'auto','encoder':'hevc_nvenc','bitrate_mbps':40,'rate_control':'cbr','quality':20,'preset':'p1','draw_mouse':True,'log_verbose':False,'close_action':'quit','check_updates':False,'notify':False,'auto_stream':False,'match_phone':False,'touch':False,'capture_gpu':'','privacy_accepted':'1','language':'zh','window':'1322x988+320+320'})
for p in c.list_stage_processes(): c.kill_stage_processes(note)
h.ensure_unlocked(note)
adb('reverse','--remove-all', timeout=15)
res = {'trials': []}
# Trial 1: auto-exit ON, host stops stream -> phone exits ~5s
start_phone()
fg, pid, _ = phone_state(); note('T1 before stream fg=%s pid=%s' % (fg, pid))
proc, hwnd = launch_gui(data, 'T1')
time.sleep(3.0)
pat, _ = h.start_stream_and_wait(data, hwnd, log=note, timeout=60)
note('T1 start=%r' % (pat,))
time.sleep(3.0)
fg, pid, _ = phone_state(); note('T1 streaming fg=%s pid=%s' % (fg, pid))
c.stop_stream_click(hwnd, data, log=note)
t0 = time.time()
el, pid, resu = wait_fg_off(t0, 14)
lc = logcat_auto()
note('T1 stop->gone=%s pid=%s' % (el, pid)); note('T1 logcat=%r' % (lc[-5:],))
res['trials'].append({'name':'T1_on_stop','elapsed_s':el,'pid':pid,'logcat':lc[-6:]})
c.graceful_quit(proc, hwnd, data, log=note)
time.sleep(1.0)
# Trial 2: toggle OFF via phone UI, host stops stream -> phone stays
start_phone()
tap(3140, 60, 1.2)
tap(1062, 1545, 0.8)
adb('shell','screencap','-p','/sdcard/_ph.png', timeout=10)
adb('pull','/sdcard/_ph.png', os.path.join(OUT,'autoexit_off.png'), timeout=10)
adb('shell','rm','/sdcard/_ph.png', timeout=10)
tap(200, 1000, 0.8)
fg, pid, _ = phone_state(); note('T2 settings toggled off fg=%s pid=%s' % (fg, pid))
proc, hwnd = launch_gui(data, 'T2')
time.sleep(3.0)
pat, _ = h.start_stream_and_wait(data, hwnd, log=note, timeout=60)
note('T2 start=%r' % (pat,))
time.sleep(3.0)
c.stop_stream_click(hwnd, data, log=note)
t0 = time.time(); time.sleep(9.0)
fg, pid, _ = phone_state(); el, _, _ = wait_fg_off(t0, 1)
lc = logcat_auto()
note('T2 after 9s stop: fg=%s pid=%s gone_at=%s' % (fg, pid, el))
res['trials'].append({'name':'T2_off_stop','fg_after_9s':fg,'pid':pid,'logcat':lc[-6:]})
c.graceful_quit(proc, hwnd, data, log=note)
time.sleep(1.0)
# Trial 3: toggle ON again via phone UI; host quits while streaming -> phone exits ~5s
tap(3140, 60, 1.2)
tap(1062, 1545, 0.8)
tap(200, 1000, 0.8)
fg, pid, _ = phone_state(); note('T3 toggled on fg=%s pid=%s' % (fg, pid))
proc, hwnd = launch_gui(data, 'T3')
time.sleep(3.0)
pat, _ = h.start_stream_and_wait(data, hwnd, log=note, timeout=60)
note('T3 start=%r' % (pat,))
time.sleep(3.0)
gq = c.graceful_quit(proc, hwnd, data, log=note)
note('T3 host quit=%r' % (gq,))
t0 = time.time()
el, pid, resu = wait_fg_off(t0, 16)
lc = logcat_auto()
note('T3 hostquit->gone=%s pid=%s' % (el, pid)); note('T3 logcat=%r' % (lc[-5:],))
res['trials'].append({'name':'T3_on_hostquit','elapsed_s':el,'pid':pid,'logcat':lc[-6:]})
adb('reverse','--remove-all', timeout=15)
adb('shell','am','force-stop','com.droidextend', timeout=10)
with open(os.path.join(OUT,'result.json'),'w',encoding='utf-8') as f: json.dump(res, f, ensure_ascii=False, indent=2)
note('DONE'); print('DONE')