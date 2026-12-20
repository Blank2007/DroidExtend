# -*- coding: utf-8 -*-
"""Stage 14 real update chain: 3.0.9 test build -> published 3.2.0 via in-app update."""
import os, sys, time, json, shutil, subprocess, ctypes, ctypes.wintypes, hashlib, re
sys.path.insert(0, r'D:\probe_test\stage11-e2e')
import common11 as c, harness11 as h

ROOT = r'D:\probe_test\stage14\update-chain-320'
APP = os.path.join(ROOT, 'app')
OUT = os.path.join(ROOT, 'run')
LOG = os.path.join(ROOT, 'probe.log')
SRC_309 = r'D:\dsh projects\droid-extend\dist\dx-app-3.0.9.exe'
SHA_309 = '7f36b6db2fd780d82db71b23b30b075c8afd0328c52720490cb9433d2dd83c3c'
SHA_320_APP = 'd8b829f3b6cc9d04b792749fe925ccccb63d947eca0037d23fcdaf0a13b002fb'
CHECKS = {}
lines = []
def log(msg):
    t = time.strftime('%H:%M:%S')
    s = '[%s] %s' % (t, msg)
    print(s, flush=True)
    lines.append(s)
    with open(LOG, 'a', encoding='utf-8') as f:
        f.write(s + '\n')
def check(name, ok, detail=None):
    CHECKS[name] = bool(ok)
    log(('PASS ' if ok else 'FAIL ') + name + ((' | ' + str(detail)) if detail is not None else ''))

def procs():
    try:
        out = subprocess.run(['tasklist', '/FO', 'CSV', '/NH'], capture_output=True, text=True, timeout=15).stdout
    except Exception:
        return []
    rows = []
    for line in out.splitlines():
        parts = [p.strip('"') for p in line.split('","')]
        if len(parts) >= 2:
            try:
                rows.append((parts[0].lower(), int(parts[1])))
            except Exception:
                pass
    return rows

def procs_named(*names):
    ns = [n.lower() for n in names]
    return [(n, p) for n, p in procs() if n in ns or any(n.startswith(x) for x in ns)]

def consent_running():
    return any(n == 'consent.exe' for n, _ in procs())

def setup_procs():
    return [(n, p) for n, p in procs() if 'droidextend-setup' in n or n in ('setup.tmp', 'setup.exe') and 'droidextend' in n]

def droid_procs():
    return [p for n, p in procs() if n == 'droidextend.exe']

def read_log_tail(n=40):
    try:
        with open(os.path.join(APP, 'DroidExtend.log'), encoding='utf-8', errors='replace') as f:
            t = f.read()
        return '\n'.join(t.splitlines()[-n:])
    except OSError:
        return ''

def main():
    os.makedirs(OUT, exist_ok=True)
    open(LOG, 'w', encoding='utf-8').close()
    for p in [APP]:
        if os.path.isdir(p):
            shutil.rmtree(p, ignore_errors=True)
    os.makedirs(APP, exist_ok=True)
    shutil.copy2(SRC_309, os.path.join(APP, 'DroidExtend.exe'))
    src_sha = c.sha256_file(os.path.join(APP, 'DroidExtend.exe'))
    check('staged_309_hash', src_sha == SHA_309, src_sha)
    s = dict(c.BASE_SETTINGS)
    s.update({'mode': 'mirror', 'fps': 60, 'touch': False, 'close_action': 'quit',
              'log_verbose': False, 'notify': False, 'check_updates': True, 'check_prerelease': False,
              'bitrate_mbps': 40, 'language': 'zh', 'update_dir': os.path.join(APP, 'updates'),
              'update_offered': '', 'privacy_accepted': '1'})
    with open(os.path.join(APP, 'settings.json'), 'w', encoding='utf-8') as f:
        json.dump(s, f, ensure_ascii=False, indent=2)
    env = os.environ.copy(); env.pop('DROIDEXTEND_HOME', None)
    env['DX_NO_ELEVATE'] = '1'
    env['HTTPS_PROXY'] = 'http://127.0.0.1:7897'
    env['HTTP_PROXY'] = 'http://127.0.0.1:7897'
    stderr_f = open(os.path.join(OUT, 'stderr-309.log'), 'wb')
    proc = subprocess.Popen([os.path.join(APP, 'DroidExtend.exe'), '--no-elevate', '--data-dir', APP],
                            env=env, cwd=APP, stdout=stderr_f, stderr=subprocess.STDOUT)
    log('launched 3.0.9 pid=%s' % proc.pid)
    hwnd = h.find_pid_window(proc.pid, timeout=25)
    check('window_309', bool(hwnd), hwnd)
    if not hwnd:
        proc.kill(); return
    time.sleep(1.5); h.activate(hwnd)
    pat, txt = c.wait_log(APP, [r'发现新版本 v3\.2\.0', r'检查更新失败'], timeout=60)
    log9 = c.readlog(APP)
    check('auto_check_found_320', '发现新版本 v3.2.0' in log9 and '（当前 v3.0.9）' in log9, [l for l in log9.splitlines() if '最新' in l or '新版本' in l or '查询' in l or '失败' in l])
    if '发现新版本 v3.2.0' not in log9:
        try: proc.kill()
        except Exception: pass
        with open(os.path.join(OUT, 'result.json'), 'w', encoding='utf-8') as f:
            json.dump({'error': 'update check failed', 'checks': CHECKS}, f, ensure_ascii=False, indent=2)
        return
    time.sleep(2.0)
    h.snap(hwnd, OUT, '01-update-modal.png')
    log('clicking install button (1000,832)')
    h.clk(hwnd, 1000, 832, 0.8)
    # watch download / install
    t0 = time.time(); saw_download = False; saw_done = False; saw_installing = False
    shot_progress = False; shot_installing = False
    consent_seen = False; consent_episodes = 0; consent_last = False
    uac_prompt_at = None
    exit_code = None
    while time.time() - t0 < 240:
        txt = c.readlog(APP)
        if '开始下载' in txt and not saw_download:
            saw_download = True; log('download started')
            h.snap(hwnd, OUT, '02-downloading.png'); shot_progress = True
        if not shot_progress and time.time() - t0 > 8 and hwnd and c.user32.IsWindow(hwnd):
            h.snap(hwnd, OUT, '02-downloading.png'); shot_progress = True
        if '下载完成并通过校验' in txt and not saw_done:
            saw_done = True; log('download verified: ' + [l for l in txt.splitlines() if '下载完成' in l][-1])
        if saw_done and not saw_installing:
            saw_installing = True; log('installer handoff')
            try: h.snap(hwnd, OUT, '03-installing.png')
            except Exception: pass
            shot_installing = True
        # detect new process / consent / installer
        cr = consent_running()
        if cr and not consent_last:
            consent_episodes += 1
            if uac_prompt_at is None:
                uac_prompt_at = time.strftime('%H:%M:%S')
                log('UAC consent.exe detected (episode %d) -- waiting for user click' % consent_episodes)
        consent_last = cr
        if cr: consent_seen = True
        sp = setup_procs()
        dp = droid_procs()
        if saw_done and not cr and sp:
            log('setup process running: %s' % sp)
        if proc.poll() is not None and exit_code is None:
            exit_code = proc.returncode
            log('launcher 3.0.9 exited rc=%s' % exit_code)
        # success condition: a DroidExtend process different from launcher and not consent, and log shows 3.1.0 start
        if saw_done and exit_code is not None:
            ap = os.path.join(APP, 'updates', 'apply_update.log')
            if os.path.exists(ap):
                al = open(ap, encoding='utf-8', errors='replace').read()
                if 'installer exit code' in al and 'installer exit code 0' not in al:
                    log('installer failed: ' + [l for l in al.splitlines() if 'installer exit code' in l][-1]); break
            new_pids = [p for p in dp if p != proc.pid]
            if new_pids and 'v3.2.0 启动' in c.readlog(APP):
                log('new DroidExtend process: %s' % new_pids)
                break
        time.sleep(0.4)
    total_wait = round(time.time() - t0, 1)
    log('phase1 wait %.1fs consent_episodes=%d' % (total_wait, consent_episodes))
    dtxt = c.readlog(APP)
    check('download_started', '开始下载 DroidExtend-Setup-3.2.0.exe' in dtxt, [l for l in dtxt.splitlines() if '开始下载' in l])
    dl_lines = [l for l in dtxt.splitlines() if '下载完成' in l]
    check('download_verified', bool(dl_lines) and 'DroidExtend-Setup-3.2.0.exe' in dl_lines[-1] and 'sha256' in dl_lines[-1] and '74f1c6d5' in dl_lines[-1], dl_lines)
    check('handoff_logged', '即将退出，由' in dtxt and 'apply_update.ps1' in dtxt, [l for l in dtxt.splitlines() if '即将退出' in l])
    check('uac_consent_seen', consent_episodes >= 1, consent_episodes)
    check('launcher_exit_code_zero', exit_code == 0, exit_code)
    # wait for new window
    new_pid = None
    t1 = time.time()
    while time.time() - t1 < 60:
        dps = [p for p in droid_procs() if p != proc.pid]
        if dps:
            new_pid = dps[0]
            break
        time.sleep(0.4)
    check('new_app_process', bool(new_pid), new_pid)
    new_hwnd = h.find_pid_window(new_pid, timeout=30) if new_pid else 0
    check('new_app_window', bool(new_hwnd), new_hwnd)
    if new_hwnd:
        time.sleep(2.0); h.activate(new_hwnd)
        h.snap(new_hwnd, OUT, '04-updated-window.png')
    # wait for new app log
    nt = ''
    t2 = time.time()
    while time.time() - t2 < 30:
        nt = c.readlog(APP)
        if 'v3.2.0 启动' in nt and '已是最新版本 v3.2.0。' in nt:
            break
        time.sleep(0.4)
    time.sleep(1.0)
    nt = c.readlog(APP)
    check('new_app_log_320', 'DroidExtend v3.2.0 启动' in nt, [l for l in nt.splitlines() if '启动' in l][-3:])
    check('new_app_auto_check_latest', '已是最新版本 v3.2.0。' in nt, [l for l in nt.splitlines() if '最新版本' in l][-3:])
    if new_hwnd:
        h.snap(new_hwnd, OUT, '05-updated-main.png')
    # installed exe hash + version
    inst = os.path.join(APP, 'DroidExtend.exe')
    inst_sha = c.sha256_file(inst)
    inst_size = os.path.getsize(inst)
    check('installed_exe_matches_320', inst_sha == SHA_320_APP and inst_size == 5450240, {'size': inst_size, 'sha256': inst_sha})
    v = c.version_output(inst)
    check('installed_exe_version_320', 'DroidExtend 3.2.0' in v.get('stdout', ''), v.get('stdout'))
    # updates dir cleanup
    upd_dir = os.path.join(APP, 'updates')
    files = sorted(os.listdir(upd_dir)) if os.path.isdir(upd_dir) else []
    log('updates dir: %s' % files)
    check('installer_removed', not any(f.lower().endswith('.exe') for f in files), files)
    check('apply_script_removed', 'apply_update.ps1' not in files, files)
    check('apply_log_exists', 'apply_update.log' in files, files)
    apply_log = ''
    if 'apply_update.log' in files:
        apply_log = open(os.path.join(upd_dir, 'apply_update.log'), encoding='utf-8', errors='replace').read()
        shutil.copy2(os.path.join(upd_dir, 'apply_update.log'), os.path.join(OUT, 'apply_update.log'))
    for needle in ['started', 'waiting for the running app to exit', 'app is gone; running the installer', 'installer exit code 0', 'starting the new build', 'installer removed', 'done']:
        check('apply_log_' + needle.split(';')[0].replace(' ', '_').replace("'", ''), needle in apply_log, None)
    # settings preserved
    try:
        s2 = json.load(open(os.path.join(APP, 'settings.json'), encoding='utf-8'))
        check('settings_preserved', s2.get('mode') == 'mirror' and str(s2.get('bitrate_mbps')) == '40' and s2.get('check_updates') is True, {k: s2.get(k) for k in ('mode', 'bitrate_mbps', 'check_updates', 'language')})
    except Exception as e:
        check('settings_preserved', False, str(e))
    # no extra UAC during new app run
    check('no_extra_uac_after_update', consent_episodes == 1 and not consent_running(), consent_episodes)
    # graceful quit new app
    log('graceful quit new app pid=%s hwnd=%s' % (new_pid, new_hwnd))
    gq = {}
    if new_hwnd:
        c.user32.PostMessageW(new_hwnd, 0x0010, 0, 0)
        t3 = time.time(); rc = None
        while time.time() - t3 < 20:
            if not droid_procs():
                rc = 0; break
            time.sleep(0.4)
        gq = {'exit_code': rc if rc is not None else 'still_running', 'seconds': round(time.time() - t3, 1), 'wm_close_sent': True}
    check('new_app_graceful_quit', gq.get('exit_code') == 0, gq)
    final_log = c.readlog(APP)
    check('clean_shutdown_log', '收尾完成，退出。' in final_log, None)
    shutil.copy2(os.path.join(APP, 'DroidExtend.log'), os.path.join(OUT, 'DroidExtend.log'))
    shutil.copy2(os.path.join(APP, 'settings.json'), os.path.join(OUT, 'settings.json'))
    res = {'started': time.strftime('%Y-%m-%d %H:%M:%S'), 'src_309_sha256': src_sha, 'installed_320_sha256': inst_sha,
           'installed_320_size': inst_size, 'version_output': v, 'consent_episodes': consent_episodes,
           'uac_prompt_at': uac_prompt_at, 'launcher_exit': exit_code, 'new_pid': new_pid, 'new_hwnd': new_hwnd,
           'updates_dir': files, 'graceful_quit': gq, 'checks': CHECKS,
           'pass': sum(1 for x in CHECKS.values() if x), 'total': len(CHECKS),
           'finished': time.strftime('%Y-%m-%d %H:%M:%S')}
    with open(os.path.join(OUT, 'result.json'), 'w', encoding='utf-8') as f:
        json.dump(res, f, ensure_ascii=False, indent=2)
    log('SUMMARY %d/%d' % (res['pass'], res['total']))

if __name__ == '__main__':
    try:
        main()
    except Exception as e:
        import traceback
        log('EXC ' + repr(e)); log(traceback.format_exc())
        try:
            with open(os.path.join(OUT, 'result.json'), 'w', encoding='utf-8') as f:
                json.dump({'error': repr(e), 'checks': CHECKS}, f, ensure_ascii=False, indent=2)
        except Exception: pass