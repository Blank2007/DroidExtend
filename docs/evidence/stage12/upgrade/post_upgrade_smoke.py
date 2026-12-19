# -*- coding: utf-8 -*-
import os, sys, time, json, shutil, subprocess
sys.path.insert(0, r'D:\probe_test\stage11-e2e')
import common11 as c
import harness11 as h
INSTALLED = r'D:\DroidExtend\DroidExtend.exe'
OUT = r'D:\probe_test\stage12-upgrade\evidence'
DATA = r'D:\probe_test\stage12-upgrade\data-smoke'
os.makedirs(OUT, exist_ok=True)
res = {'exe': INSTALLED, 'exe_sha256': c.sha256_file(INSTALLED), 'exe_bytes': os.path.getsize(INSTALLED), 'at': c.now_iso(), 'checks': {}}
def chk(name, ok, detail=None):
    res['checks'][name] = {'ok': bool(ok), 'detail': detail}
    print(('PASS ' if ok else 'FAIL ') + name + ('' if detail is None else ' :: ' + str(detail)[:400]))
# 1. version
env = os.environ.copy(); env.pop('DROIDEXTEND_HOME', None)
rc, out, err = c.run_cmd([INSTALLED, '--version'], timeout=20, cwd=r'D:\DroidExtend', env=env)
res['version'] = {'rc': rc, 'stdout': out.strip(), 'stderr': err.strip()}
chk('version_3_0_2', rc == 0 and 'DroidExtend 3.0.2' in out, out.strip())
# 2. launch installed exe with isolated data dir
c.prepare_data_dir(DATA, {'mode': 'mirror', 'fps': 60, 'width': 1920, 'height': 1080, 'touch': True, 'install_apk': False, 'check_updates': False, 'notify': False})
t0 = time.time()
proc = subprocess.Popen([INSTALLED, '--data-dir', DATA], env=env, cwd=r'D:\DroidExtend', stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
hwnd = h.find_pid_window(proc.pid, timeout=25)
res['launch'] = {'pid': proc.pid, 'hwnd': hwnd, 'window_s': round(time.time()-t0, 2)}
chk('window_appears', hwnd != 0, res['launch'])
pat, text = c.wait_log(DATA, [r'tray icon ready'], timeout=20)
time.sleep(2.2)
log_text = c.readlog(DATA)
chk('log_version_3_0_2', 'DroidExtend v3.0.2' in log_text, [l for l in log_text.splitlines() if 'DroidExtend v' in l][:3])
chk('log_tray_ready', 'tray icon ready' in log_text, [l for l in log_text.splitlines() if 'tray' in l][:3])
res['shot_main'] = h.snap(hwnd, OUT, '01_installed_main.png')
chk('main_screenshot', res['shot_main'].get('nonblank') and res['shot_main'].get('bytes', 0) > 10000, res['shot_main'])
# 3. open settings -> about
act = h.clk(hwnd, 1288, 66, wait=1.6)
res['shot_settings'] = h.snap(hwnd, OUT, '02_installed_settings.png')
h.clk(hwnd, 75, 469, wait=1.4)
res['shot_about'] = h.snap(hwnd, OUT, '03_installed_about.png')
chk('settings_opened', res['shot_settings'].get('nonblank') and res['shot_settings'].get('sha256') != res['shot_main'].get('sha256'), {'activated': act})
chk('about_page_rendered', res['shot_about'].get('nonblank') and res['shot_about'].get('sha256') != res['shot_settings'].get('sha256'), {'size': res['shot_about'].get('size')})
# close settings (Done button 1249,121) then graceful quit
h.clk(hwnd, 1249, 121, wait=0.8)
quit_res = c.graceful_quit(proc, hwnd, DATA, log=print, timeout=18)
res['quit'] = quit_res
chk('clean_exit', quit_res.get('exit_code') == 0, quit_res)
log_text = c.readlog(DATA)
c.archive_text(os.path.join(OUT, 'installed-smoke.log'), log_text)
res['log_tail'] = log_text.splitlines()[-12:]
leftover = [p for p in c.list_stage_processes() if 'DroidExtend' in (p.get('name') or '')]
res['leftover'] = leftover
chk('no_leftover_process', len(leftover) == 0, leftover)
res['finished'] = c.now_iso()
c.write_json(os.path.join(OUT, 'post-upgrade-smoke.json'), res)
passed = sum(1 for v in res['checks'].values() if v['ok']); total = len(res['checks'])
print('SUMMARY %d/%d' % (passed, total))
sys.exit(0 if passed == total else 1)