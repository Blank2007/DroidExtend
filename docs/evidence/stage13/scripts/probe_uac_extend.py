# -*- coding: utf-8 -*-
"""Stage 13: UAC self-elevation + extend-mode real-device probe.

Launches the staged DroidExtend.exe exactly like a normal double-click
(implicit GUI: --data-dir X --stream, NO --no-elevate). The user clicks the
single UAC prompt. Verifies: one UAC prompt, elevated relaunch, extend display
streaming, no console/PowerShell windows, no further UAC during stream or
shutdown, driver cleaned up on quit.
"""
import ctypes, json, os, re, shutil, subprocess, sys, threading, time
from ctypes import wintypes
sys.path.insert(0, r'D:\probe_test\stage11-e2e')
import common11 as c
import harness11 as h
from PIL import Image

OUT = r'D:\probe_test\stage13\uac-extend'
DATA = os.path.join(OUT, 'data')
PHONE = os.path.join(OUT, 'uac-extend-phone.png')
RESULT = os.path.join(OUT, 'result.json')
LOG = os.path.join(OUT, 'probe.log')
start_ts = time.time()
HOST_T0 = time.strftime('%H:%M:%S')

def log(msg):
    line = '[%s +%5.1fs] %s' % (time.strftime('%H:%M:%S'), time.time() - start_ts, msg)
    print(line, flush=True)
    try:
        with open(LOG, 'a', encoding='utf-8') as f:
            f.write(line + '\n')
    except OSError:
        pass

CHECKS = []
def chk(name, ok, detail=''):
    CHECKS.append({'name': name, 'ok': bool(ok), 'detail': str(detail)[:600]})
    log('%s %s %s' % ('PASS' if ok else 'FAIL', name, detail))

# ---- Win32 helpers -------------------------------------------------------
k32 = ctypes.WinDLL('kernel32', use_last_error=True)
adv = ctypes.WinDLL('advapi32', use_last_error=True)
u32 = ctypes.WinDLL('user32', use_last_error=True)

class PROCESSENTRY32W(ctypes.Structure):
    _fields_ = [('dwSize', wintypes.DWORD), ('cntUsage', wintypes.DWORD), ('th32ProcessID', wintypes.DWORD),
                ('th32DefaultHeapID', ctypes.c_size_t), ('th32ModuleID', wintypes.DWORD), ('cntThreads', wintypes.DWORD),
                ('th32ParentProcessID', wintypes.DWORD), ('pcPriClassBase', wintypes.LONG), ('dwFlags', wintypes.DWORD),
                ('szExeFile', wintypes.WCHAR * 260)]
k32.CreateToolhelp32Snapshot.restype = wintypes.HANDLE
k32.CreateToolhelp32Snapshot.argtypes = [wintypes.DWORD, wintypes.DWORD]
k32.Process32FirstW.argtypes = [wintypes.HANDLE, ctypes.POINTER(PROCESSENTRY32W)]
k32.Process32NextW.argtypes = [wintypes.HANDLE, ctypes.POINTER(PROCESSENTRY32W)]
k32.CloseHandle.argtypes = [wintypes.HANDLE]
INVALID_HANDLE_VALUE = ctypes.c_void_p(-1).value

def list_procs():
    snap = k32.CreateToolhelp32Snapshot(0x2, 0)
    if not snap or snap == INVALID_HANDLE_VALUE:
        return []
    res = []
    try:
        pe = PROCESSENTRY32W(); pe.dwSize = ctypes.sizeof(PROCESSENTRY32W)
        if not k32.Process32FirstW(snap, ctypes.byref(pe)):
            return []
        while True:
            res.append({'pid': int(pe.th32ProcessID), 'ppid': int(pe.th32ParentProcessID), 'name': pe.szExeFile})
            if not k32.Process32NextW(snap, ctypes.byref(pe)):
                break
    finally:
        k32.CloseHandle(snap)
    return res

def is_elevated(pid):
    k32.OpenProcess.restype = wintypes.HANDLE
    k32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    hproc = k32.OpenProcess(0x1000, False, int(pid))
    if not hproc:
        return None
    tok = wintypes.HANDLE()
    adv.OpenProcessToken.argtypes = [wintypes.HANDLE, wintypes.DWORD, ctypes.POINTER(wintypes.HANDLE)]
    ok = adv.OpenProcessToken(hproc, 0x0008, ctypes.byref(tok))
    if not ok:
        k32.CloseHandle(hproc)
        return None
    elev = wintypes.DWORD(0); ret = wintypes.DWORD(0)
    adv.GetTokenInformation.argtypes = [wintypes.HANDLE, wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD)]
    ok = adv.GetTokenInformation(tok, 20, ctypes.byref(elev), ctypes.sizeof(elev), ctypes.byref(ret))
    k32.CloseHandle(tok); k32.CloseHandle(hproc)
    return bool(elev.value) if ok else None

u32.IsWindowVisible.argtypes = [wintypes.HWND]
u32.GetWindowTextLengthW.argtypes = [wintypes.HWND]
u32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
u32.GetClassNameW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
u32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
u32.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
u32.IsWindow.argtypes = [wintypes.HWND]
u32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
ENUMPROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
u32.EnumWindows.argtypes = [ENUMPROC, wintypes.LPARAM]

def list_windows():
    res = []
    def cb(hwnd, lparam):
        if not u32.IsWindowVisible(hwnd):
            return True
        n = u32.GetWindowTextLengthW(hwnd)
        tbuf = ctypes.create_unicode_buffer(n + 1); u32.GetWindowTextW(hwnd, tbuf, n + 1)
        cbuf = ctypes.create_unicode_buffer(256); u32.GetClassNameW(hwnd, cbuf, 256)
        pid = wintypes.DWORD(0); u32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
        rc = wintypes.RECT(); u32.GetWindowRect(hwnd, ctypes.byref(rc))
        res.append({'hwnd': int(hwnd), 'title': tbuf.value, 'cls': cbuf.value, 'pid': int(pid.value),
                    'rect': [int(rc.left), int(rc.top), int(rc.right), int(rc.bottom)]})
        return True
    u32.EnumWindows(ENUMPROC(cb), 0)
    return res

INTERESTING = {'consent.exe', 'droidextend.exe', 'powershell.exe', 'pwsh.exe', 'cmd.exe', 'conhost.exe',
               'droidcapture.exe', 'ffmpeg.exe', 'adb.exe', 'msedgewebview2.exe', 'werfault.exe'}
CONSOLE_CLASSES = {'ConsoleWindowClass', 'CASCADIA_HOSTING_WINDOW_CLASS', 'PseudoConsoleWindow'}

class Audit(threading.Thread):
    daemon = True
    def __init__(self, base_pids, base_wins):
        threading.Thread.__init__(self)
        self.base_pids = base_pids
        self.base_win_keys = set((w['cls'], w['title'], w['pid']) for w in base_wins)
        self.stop_evt = threading.Event()
        self.lock = threading.Lock()
        self.procs = {}       # pid -> {name, ppid, first, last}
        self.consent_eps = [] # [{first,last,pids}]
        self.consent_active = False
        self.consent_last = 0.0
        self.windows = {}     # (cls,title,pid) -> {first,last,count,rect}
        self.samples = 0
        self.win_samples = 0
        self.last_win_poll = 0.0

    def run(self):
        while not self.stop_evt.is_set():
            now = time.time()
            try:
                procs = list_procs()
            except Exception:
                procs = []
            consent_now = []
            with self.lock:
                self.samples += 1
                for p in procs:
                    if p['pid'] not in self.base_pids:
                        ent = self.procs.get(p['pid'])
                        if ent is None:
                            ent = {'pid': p['pid'], 'ppid': p['ppid'], 'name': p['name'], 'first': now, 'last': now}
                            self.procs[p['pid']] = ent
                            if p['name'].lower() in INTERESTING:
                                log('proc+ %s pid=%d ppid=%d' % (p['name'], p['pid'], p['ppid']))
                        ent['last'] = now
                    if p['name'].lower() == 'consent.exe':
                        consent_now.append(p['pid'])
                if consent_now:
                    if not self.consent_active or now - self.consent_last > 1.0:
                        self.consent_eps.append({'first': now, 'last': now, 'pids': []})
                        log('consent.exe episode start pids=%s' % consent_now)
                    ep = self.consent_eps[-1]
                    ep['last'] = now
                    for pid in consent_now:
                        if pid not in ep['pids']:
                            ep['pids'].append(pid)
                    self.consent_active = True
                    self.consent_last = now
                elif self.consent_active and now - self.consent_last > 1.0:
                    self.consent_active = False
                    log('consent.exe episode end')
            if now - self.last_win_poll >= 0.35:
                self.last_win_poll = now
                try:
                    wins = list_windows()
                except Exception:
                    wins = []
                with self.lock:
                    self.win_samples += 1
                    for w in wins:
                        key = (w['cls'], w['title'], w['pid'])
                        if key in self.base_win_keys:
                            continue
                        ent = self.windows.get(key)
                        if ent is None:
                            ent = {'cls': w['cls'], 'title': w['title'], 'pid': w['pid'], 'first': now, 'last': now,
                                   'count': 0, 'rect': w['rect'], 'hwnd': w['hwnd']}
                            self.windows[key] = ent
                        ent['last'] = now; ent['count'] += 1; ent['rect'] = w['rect']
            time.sleep(0.1)

    def snapshot(self):
        with self.lock:
            return {'procs': {str(k): dict(v) for k, v in self.procs.items()},
                    'consent_eps': [dict(e) for e in self.consent_eps],
                    'windows': [dict(v) for v in self.windows.values()],
                    'samples': self.samples, 'win_samples': self.win_samples}

def env_clean():
    env = os.environ.copy(); env.pop('DROIDEXTEND_HOME', None); env.pop('DX_NO_ELEVATE', None)
    return env

def display_status():
    rc, out, err = c.run_cmd([c.STAGE_EXE, 'display', 'status', '--json'], timeout=40, cwd=c.STAGE_DIR, env=env_clean())
    obj = None
    i = out.find('{'); j = out.rfind('}')
    if i >= 0 and j > i:
        try: obj = json.loads(out[i:j + 1])
        except Exception: obj = None
    return {'rc': rc, 'obj': obj, 'stderr': (err or '')[-200:]}

def summ(st):
    o = st.get('obj') or {}
    s = o.get('summary') or {}
    v = o.get('vdd') or {}
    return {'admin': s.get('admin'), 'monitors': s.get('monitors'), 'ours': s.get('ours'), 'state': s.get('state'),
            'vdd_enabled': v.get('enabled'), 'vdd_state': v.get('state'),
            'nodes': [{'id': n.get('id'), 'problem': n.get('problem'), 'status': n.get('status')} for n in (v.get('node') or [])]}

def read_host_log():
    try:
        with open(os.path.join(DATA, 'DroidExtend.log'), encoding='utf-8', errors='replace') as f:
            return f.read()
    except OSError:
        return ''

def wait_for(fn, timeout, step=0.3):
    t0 = time.time()
    while time.time() - t0 < timeout:
        v = fn()
        if v:
            return v
        time.sleep(step)
    return None

def main():
    os.makedirs(OUT, exist_ok=True)
    open(LOG, 'w', encoding='utf-8').close()
    log('stage exe: %s sha256=%s' % (c.STAGE_EXE, c.sha256_file(c.STAGE_EXE)))
    if c.list_stage_processes():
        log('stale stage processes: %s' % c.list_stage_processes())
        c.kill_stage_processes(log)
    if not h.ensure_adb(log):
        chk('adb_ready', False, 'adb not ready')
        return finish({})
    unlocked = h.ensure_unlocked(log)
    log('phone unlocked=%s' % unlocked)
    c.prepare_data_dir(DATA, {
        'mode': 'extend', 'fps': 60, 'width': 1920, 'height': 1080, 'hz': 60,
        'match_phone': False, 'encoder': 'h264_nvenc', 'backend': 'auto',
        'auto_stream': True, 'auto_stream_wait': 30, 'close_action': 'quit',
        'touch': False, 'notify': False, 'vdd_off_mode': 'deep',
    })
    with open(os.path.join(DATA, 'settings.json'), encoding='utf-8') as f:
        eff = json.load(f)
    log('effective settings: ' + json.dumps({k: eff.get(k) for k in ('mode','width','height','hz','encoder','match_phone','auto_stream','auto_stream_wait','close_action','vdd_off_mode')}, ensure_ascii=False))
    base = display_status()
    base_s = summ(base)
    log('baseline status: ' + json.dumps(base_s, ensure_ascii=False))
    chk('baseline_vdd_not_active', base_s['ours'] == 0 and base_s['monitors'] == 1, json.dumps(base_s))
    base_pids = set(p['pid'] for p in list_procs())
    base_wins = list_windows()
    log('baseline visible windows=%d, processes=%d' % (len(base_wins), len(base_pids)))
    audit = Audit(base_pids, base_wins)
    audit.start()
    t_launch = time.time()
    proc = subprocess.Popen([c.STAGE_EXE, '--data-dir', DATA, '--stream'], cwd=c.STAGE_DIR, env=env_clean(),
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    log('launched implicit GUI pid=%d (no --no-elevate): %s --data-dir %s --stream' % (proc.pid, c.STAGE_EXE, DATA))
    orig_pid = proc.pid
    t = {}

    def find_elevated():
        for p in list_procs():
            if p['name'].lower() == 'droidextend.exe' and p['pid'] != orig_pid:
                e = is_elevated(p['pid'])
                if e:
                    return {'pid': p['pid'], 'ppid': p['ppid'], 'elevated': e}
        return None
    elev = None; cancel_info = None; t_wait0 = time.time(); consent_ended_at = None
    while time.time() - t_wait0 < 240:
        elev = find_elevated()
        if elev:
            break
        snap_w = audit.snapshot()
        if snap_w['consent_eps'] and not audit.consent_active and consent_ended_at is None:
            consent_ended_at = time.time()
        if consent_ended_at is not None and time.time() - consent_ended_at > 3.0:
            dlg_wins = [w for w in list_windows() if w['pid'] == orig_pid]
            if dlg_wins:
                cancel_info = {'kind': 'cancelled_dialog', 'window': dlg_wins[0], 'orig_exit': proc.poll()}
                log('detected non-elevated dialog after UAC cancel: %s' % json.dumps(dlg_wins[0], ensure_ascii=False))
                try:
                    c.shot(dlg_wins[0]['hwnd'], os.path.join(OUT, 'cancelled-dialog.png'))
                except Exception as ex:
                    log('dialog screenshot failed: %s' % ex)
                u32.PostMessageW(dlg_wins[0]['hwnd'], 0x0010, 0, 0)
                try:
                    proc.wait(timeout=5)
                except Exception:
                    pass
                break
            if proc.poll() is not None:
                cancel_info = {'kind': 'launcher_exited_no_elevation', 'orig_exit': proc.poll()}
                break
        if proc.poll() is not None and not snap_w['consent_eps']:
            cancel_info = {'kind': 'launcher_exited_no_consent', 'orig_exit': proc.poll()}
            break
        time.sleep(0.3)
    t['elevated_seen'] = time.time() - t_launch
    if not elev:
        snap = audit.snapshot()
        log('no elevated process; orig poll=%s cancel=%s' % (proc.poll(), json.dumps(cancel_info, ensure_ascii=False, default=str)))
        log('consent episodes: %s' % json.dumps(snap['consent_eps']))
        chk('elevated_process_started', False, 'no elevated DroidExtend.exe; orig exit=%s cancel=%s' % (proc.poll(), cancel_info))
        audit.stop_evt.set(); audit.join(timeout=2)
        return finish({'elevated': None, 'cancelled': True, 'cancel_info': cancel_info, 't': t})
    log('elevated pid=%d ppid=%d elevated=%s after %.1fs' % (elev['pid'], elev['ppid'], elev['elevated'], t['elevated_seen']))
    t_cons = [e for e in audit.snapshot()['consent_eps']]
    chk('elevated_process_started', elev['elevated'] is True, 'pid=%d elevated=%s' % (elev['pid'], elev['elevated']))
    try:
        rc0 = proc.wait(timeout=15)
    except Exception:
        rc0 = None
    chk('launcher_exited_after_relaunch', rc0 == 0, 'orig pid=%d exit=%s' % (orig_pid, rc0))
    ep_pid = elev['pid']

    def host_has(pat):
        return re.search(pat, read_host_log()) is not None
    def wait_host(pat, timeout):
        m = wait_for(lambda: host_has(pat), timeout)
        if m:
            t[pat] = time.time() - t_launch
        return m

    win = h.find_pid_window(ep_pid, timeout=20)
    t['gui_window'] = time.time() - t_launch
    chk('gui_window_visible', bool(win), 'hwnd=%s rect=%s' % (win, c.rect(win) if win else None))
    started = wait_host(r'DroidExtend v3\.1\.0 启动', 30)
    chk('log_started', started, 'host log bytes=%d' % len(read_host_log()))
    log('waiting for auto-stream / VDD attach...')
    stream_ok = wait_host(r'=== 投屏已开始：extend 1920x1080@60', 150)
    log('stream pattern matched=%s; host log tail:\n%s' % (stream_ok, '\n'.join(read_host_log().splitlines()[-12:])))
    chk('stream_started_extend', stream_ok, 'log has 投屏已开始 extend 1920x1080@60=%s' % bool(stream_ok))
    if not stream_ok:
        audit.stop_evt.set(); audit.join(timeout=2)
        return finish({'elevated': elev, 't': t, 'failure': 'stream not started'})
    t_stream_start = time.time()
    first = wait_host(r'first frame rendered', 30)
    chk('phone_first_frame_rendered', first, 'log has 手机: first frame rendered to the surface')
    dec = wait_host(r'手机: decoder configured', 15)
    chk('phone_decoder_configured', dec, 'log has 手机: decoder configured')
    stats = wait_host(r'采集 \d+ fps', 25)
    stats_lines = [l for l in read_host_log().splitlines() if re.search(r'采集 \d+ fps', l)]
    chk('host_stats_line', stats, stats_lines[-1] if stats_lines else 'none')
    native = wait_host(r'原生采集输出:|采集 native|采集 ddagrab', 10)
    enc = wait_host(r'编码器 h264_nvenc', 10)
    chk('native_capture_or_ddagrab', native, 'native/ddagrab line present')
    chk('encoder_h264_nvenc', enc, 'encoding line present')
    # display state while streaming
    st_stream = None
    for i in range(20):
        st_stream = display_status(); s = summ(st_stream)
        if s['ours'] and s['ours'] >= 1 and s['monitors'] == base_s['monitors'] + 1:
            break
        time.sleep(0.5)
    s_stream = summ(st_stream)
    log('streaming status: ' + json.dumps(s_stream, ensure_ascii=False))
    chk('display_ours_active', (s_stream['ours'] or 0) >= 1, 'ours=%s monitors=%s state=%s' % (s_stream['ours'], s_stream['monitors'], s_stream['state']))
    chk('display_monitor_count_added', s_stream['monitors'] == base_s['monitors'] + 1, 'baseline=%s now=%s' % (base_s['monitors'], s_stream['monitors']))
    chk('display_vdd_enabled', s_stream['vdd_enabled'] is True, 'enabled=%s state=%s nodes=%s' % (s_stream['vdd_enabled'], s_stream['vdd_state'], s_stream['nodes']))
    # phone screenshot + logcat perf
    time.sleep(3)
    shot = h.phone_screencap(OUT, 'uac-extend-phone.png')
    log('phone screenshot: %s' % json.dumps(shot))
    chk('phone_screenshot_nonblank', shot.get('nonblank') and shot.get('bytes', 0) > 50000, 'size=%s bytes=%s path=%s' % (shot.get('size'), shot.get('bytes'), shot.get('path')))
    rc_lc, lc = h.adb('logcat', '-d', '-s', 'DroidExtend:I', timeout=25)
    perf = [l for l in lc.splitlines() if 'perf fps=' in l]
    with open(os.path.join(OUT, 'phone-logcat.txt'), 'w', encoding='utf-8') as f:
        f.write(lc)
    chk('phone_perf_logcat', len(perf) > 0, perf[-1].strip()[:300] if perf else 'no perf line')
    # audit: no extra UAC during stream, no consoles, no shell children
    snap_mid = audit.snapshot()
    consent_total = len(snap_mid['consent_eps'])
    consent_after_stream = [e for e in snap_mid['consent_eps'] if e['first'] > t_stream_start]
    chk('no_uac_after_stream_start', len(consent_after_stream) == 0, 'episodes=%d after_stream=%d' % (consent_total, len(consent_after_stream)))
    parent_map = {p['pid']: p['ppid'] for p in snap_mid['procs'].values()}
    desc = set(); changed = True
    while changed:
        changed = False
        for pid, ppid in parent_map.items():
            if pid not in desc and (ppid == ep_pid or ppid in desc):
                desc.add(pid); changed = True
    log('elevated descendants: ' + ', '.join('%s(%d)' % (snap_mid['procs'][str(pid)]['name'], pid) for pid in sorted(desc) if str(pid) in snap_mid['procs']) if desc else 'none')
    new_wins = snap_mid['windows']
    console_wins = [w for w in new_wins if w['pid'] in desc and (w['cls'] in CONSOLE_CLASSES or (w['title'] and re.search(r'PowerShell|cmd\.exe|命令提示符|管理员:', w['title'])))]
    chk('no_console_windows', len(console_wins) == 0, json.dumps(console_wins, ensure_ascii=False)[:400])
    shell_names = {'powershell.exe', 'pwsh.exe', 'cmd.exe'}
    shell_procs = [p for p in snap_mid['procs'].values() if p['pid'] in desc and p['name'].lower() in shell_names]
    chk('no_shell_children', len(shell_procs) == 0, json.dumps(shell_procs)[:400])
    seen_names = sorted(set(p['name'] for pid, p in snap_mid['procs'].items() if p['name'].lower() in INTERESTING or int(pid) in desc))
    log('new interesting/descendant processes: ' + ', '.join('%s(%d)' % (p['name'], p['pid']) for pid, p in snap_mid['procs'].items() if p['name'].lower() in INTERESTING or int(pid) in desc))
    all_new_wins = [{'cls': w['cls'], 'title': w['title'], 'pid': w['pid'], 'rect': w['rect'], 'count': w['count']} for w in new_wins]
    log('new visible windows: ' + json.dumps(all_new_wins, ensure_ascii=False)[:1200])
    # collection of host log while streaming
    host_log_mid = read_host_log()
    # ---- shutdown: try WM_CLOSE from non-elevated probe
    hwnd = win if (win and u32.IsWindow(win)) else h.find_pid_window(ep_pid, timeout=3)
    close_res = {'hwnd': hwnd, 'wm_close_posted': False, 'exited': False}
    if hwnd:
        close_res['wm_close_posted'] = bool(u32.PostMessageW(hwnd, 0x0010, 0, 0))
    def gone():
        return all(p['pid'] != ep_pid for p in list_procs())
    closed = wait_for(gone, 12, 0.3)
    close_res['exited'] = bool(closed)
    t['close_exit'] = time.time() - t_stream_start
    if not closed:
        log('WM_CLOSE did not exit elevated app (expected UIPI); window left for user to close')
        open(os.path.join(OUT, 'NEEDS_USER_CLOSE.txt'), 'w').write('close the DroidExtend window manually')
    chk('wm_close_exit', bool(closed), json.dumps(close_res))
    consent_before_shutdown = len(audit.snapshot()['consent_eps'])
    if closed:
        time.sleep(3.0)
        host_tail = read_host_log()
        with open(os.path.join(OUT, 'host-run.log'), 'w', encoding='utf-8') as f:
            f.write(host_tail)
        clean = ('收尾完成，退出。' in host_tail) or ('会话已停止' in host_tail)
        chk('log_clean_shutdown', clean, 'tail: ' + ' | '.join(host_tail.splitlines()[-6:])[:400])
        st_post = display_status(); s_post = summ(st_post)
        log('post-quit status: ' + json.dumps(s_post, ensure_ascii=False))
        chk('vdd_released_after_quit', s_post['monitors'] == base_s['monitors'] and (s_post['ours'] or 0) == 0 and s_post['vdd_enabled'] is not True,
            'monitors=%s ours=%s vdd_enabled=%s state=%s nodes=%s' % (s_post['monitors'], s_post['ours'], s_post['vdd_enabled'], s_post['state'], s_post['nodes']))
    audit.stop_evt.set(); audit.join(timeout=2)
    snap_end = audit.snapshot()
    consent_episodes = snap_end['consent_eps']
    consent_shutdown = [e for e in consent_episodes if closed and e['first'] > t_stream_start + t.get('close_exit', 0) - 0.5]
    chk('single_uac_prompt_or_none_auto', len(consent_episodes) <= 1, 'consent.exe episodes=%d' % len(consent_episodes))
    chk('no_uac_during_shutdown', len(consent_shutdown) == 0, 'consent during shutdown=%d' % len(consent_shutdown))
    res = {'elevated': elev, 'timeline': t, 'checks': CHECKS,
           'baseline_status': base_s, 'streaming_status': s_stream,
           'consent_episodes': consent_episodes, 'new_processes': snap_end['procs'],
           'new_windows': all_new_wins, 'descendants': sorted(desc), 'phone_shot': shot, 'phone_perf': perf[-1].strip() if perf else None,
           'close': close_res, 'new_interested_names': seen_names,
           'host_log_lines': len(host_log_mid.splitlines())}
    return finish(res)

def finish(res):
    passed = sum(1 for x in CHECKS if x['ok']); total = len(CHECKS)
    res['passed'] = passed; res['total'] = total; res['ok'] = passed == total and total > 0
    res['finished_at'] = time.strftime('%Y-%m-%d %H:%M:%S')
    with open(RESULT, 'w', encoding='utf-8') as f:
        json.dump(res, f, ensure_ascii=False, indent=2)
    log('==== RESULT %d/%d ok=%s ====' % (passed, total, res['ok']))
    for x in CHECKS:
        if not x['ok']:
            log('  FAILED: %s -> %s' % (x['name'], x['detail']))
    return 0 if res['ok'] else 1

if __name__ == '__main__':
    try:
        sys.exit(main())
    except Exception:
        import traceback
        tb = traceback.format_exc()
        log('EXCEPTION:\n' + tb)
        with open(RESULT, 'w', encoding='utf-8') as f:
            json.dump({'ok': False, 'error': tb, 'checks': CHECKS}, f, ensure_ascii=False, indent=2)
        sys.exit(2)
