# -*- coding: utf-8 -*-
"""Stage 16: elevated extend probe for 3.2.2.

Run elevated through admin_service (127.0.0.1:47123). Pre-disables the VDD
node ROOT\\DISPLAY\\0001 (simulating the cross-reboot disabled state), then
launches DroidExtend.exe elevated with extend mode + auto-stream.  Verifies:
  - pnputil /enable-device fails (1167) and the hidden PowerShell fallback
    Enable-PnpDevice brings the node back;
  - extend stream starts, first frame rendered, host stats + screenshots;
  - no visible console/PowerShell/cmd windows or visible shell processes;
  - graceful quit, deep VDD off disables the node, clean shutdown log;
  - cleanup re-enables the node via PowerShell so the machine is left usable.
"""
import ctypes, json, os, re, shutil, subprocess, sys, threading, time
from ctypes import wintypes
sys.path.insert(0, r'D:\probe_test\stage11-e2e')
import common11 as c
import harness11 as h
from PIL import ImageGrab

OUT = r'D:\probe_test\stage16\extend'
DATA = os.path.join(OUT, 'data')
RESULT = os.path.join(OUT, 'result.json')
LOG = os.path.join(OUT, 'probe.log')
PNPUTIL = r'C:\Windows\System32\pnputil.exe'
PS = r'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe'
NODE = r'ROOT\DISPLAY\0001'
start_ts = time.time()

def log(msg):
    line = '[%s +%5.1fs] %s' % (time.strftime('%H:%M:%S'), time.time() - start_ts, msg)
    print(line.encode('gbk', 'replace').decode('gbk'), flush=True)
    try:
        with open(LOG, 'a', encoding='utf-8') as f:
            f.write(line + '\n')
    except OSError:
        pass

CHECKS = []
def chk(name, ok, detail=''):
    CHECKS.append({'name': name, 'ok': bool(ok), 'detail': str(detail)[:800]})
    log('%s %s %s' % ('PASS' if ok else 'FAIL', name, detail))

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
INVALID = ctypes.c_void_p(-1).value

def list_procs():
    snap = k32.CreateToolhelp32Snapshot(0x2, 0)
    if not snap or snap == INVALID:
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
    hp = k32.OpenProcess(0x1000, False, int(pid))
    if not hp:
        return None
    tok = wintypes.HANDLE()
    adv.OpenProcessToken.argtypes = [wintypes.HANDLE, wintypes.DWORD, ctypes.POINTER(wintypes.HANDLE)]
    if not adv.OpenProcessToken(hp, 0x0008, ctypes.byref(tok)):
        k32.CloseHandle(hp); return None
    elev = wintypes.DWORD(0); ret = wintypes.DWORD(0)
    adv.GetTokenInformation.argtypes = [wintypes.HANDLE, wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD)]
    ok = adv.GetTokenInformation(tok, 20, ctypes.byref(elev), ctypes.sizeof(elev), ctypes.byref(ret))
    k32.CloseHandle(tok); k32.CloseHandle(hp)
    return bool(elev.value) if ok else None

u32.IsWindowVisible.argtypes = [wintypes.HWND]
u32.GetWindowTextLengthW.argtypes = [wintypes.HWND]
u32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
u32.GetClassNameW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
u32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
u32.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
u32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
u32.IsWindow.argtypes = [wintypes.HWND]
ENUMPROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
u32.EnumWindows.argtypes = [ENUMPROC, wintypes.LPARAM]

def list_windows():
    res = []
    def cb(hwnd, lp):
        if not u32.IsWindowVisible(hwnd):
            return True
        n = u32.GetWindowTextLengthW(hwnd)
        tb = ctypes.create_unicode_buffer(n + 1); u32.GetWindowTextW(hwnd, tb, n + 1)
        cb2 = ctypes.create_unicode_buffer(256); u32.GetClassNameW(hwnd, cb2, 256)
        pid = wintypes.DWORD(0); u32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
        rc = wintypes.RECT(); u32.GetWindowRect(hwnd, ctypes.byref(rc))
        res.append({'hwnd': int(hwnd), 'title': tb.value, 'cls': cb2.value, 'pid': int(pid.value),
                    'rect': [int(rc.left), int(rc.top), int(rc.right), int(rc.bottom)]})
        return True
    u32.EnumWindows(ENUMPROC(cb), 0)
    return res

CONSOLE_CLASSES = {'ConsoleWindowClass', 'CASCADIA_HOSTING_WINDOW_CLASS', 'PseudoConsoleWindow'}
SHELL_NAMES = {'powershell.exe', 'pwsh.exe', 'cmd.exe', 'windowsterminal.exe'}

class Audit(threading.Thread):
    daemon = True
    def __init__(self, base_procs, base_windows):
        threading.Thread.__init__(self)
        self.base_procs = set(p['pid'] for p in base_procs)
        self.base_wins = set((w['cls'], w['title'], w['pid']) for w in base_windows)
        self.stop_evt = threading.Event()
        self.lock = threading.Lock()
        self.samples = 0; self.win_samples = 0
        self.bad_windows = {}; self.bad_procs = {}; self.seen = {}
    def run(self):
        while not self.stop_evt.is_set():
            now = time.time()
            try: procs = list_procs()
            except Exception: procs = []
            with self.lock:
                self.samples += 1
                for p in procs:
                    nm = p['name'].lower()
                    if nm in SHELL_NAMES or nm in ('droidextend.exe', 'droidcapture.exe', 'ffmpeg.exe'):
                        self.seen[p['pid']] = {'pid': p['pid'], 'ppid': p['ppid'], 'name': p['name']}
                    if nm in SHELL_NAMES and p['pid'] not in self.base_procs:
                        self.bad_procs[str(p['pid'])] = p
            try: wins = list_windows()
            except Exception: wins = []
            with self.lock:
                self.win_samples += 1
                for w in wins:
                    key = (w['cls'], w['title'], w['pid'])
                    if w['cls'] in CONSOLE_CLASSES and key not in self.base_wins:
                        self.bad_windows['%s|%s|%s' % key] = w
            time.sleep(0.15)
    def snap(self):
        with self.lock:
            return {'samples': self.samples, 'win_samples': self.win_samples,
                    'bad_windows': list(self.bad_windows.values()), 'bad_procs': list(self.bad_procs.values()),
                    'seen': list(self.seen.values())}

def run(argv, timeout=60):
    env = os.environ.copy(); env.pop('DROIDEXTEND_HOME', None); env.pop('DX_NO_ELEVATE', None)
    try:
        p = subprocess.run(argv, capture_output=True, timeout=timeout, cwd=c.STAGE_DIR, env=env)
        return p.returncode, p.stdout.decode('gbk', 'replace'), p.stderr.decode('gbk', 'replace')
    except Exception as e:
        return -1, '', '%s: %s' % (type(e).__name__, e)

def display_status():
    rc, out, err = run([c.STAGE_EXE, 'display', 'status', '--json'], timeout=40)
    i = out.find('{'); j = out.rfind('}')
    obj = None
    if i >= 0 and j > i:
        try: obj = json.loads(out[i:j + 1])
        except Exception: obj = None
    return {'rc': rc, 'obj': obj, 'err': (err or '')[-200:]}

def summ(st):
    o = st.get('obj') or {}
    s = o.get('summary') or {}
    v = o.get('vdd') or {}
    return {'admin': s.get('admin'), 'monitors': s.get('monitors'), 'ours': s.get('ours'), 'state': s.get('state'),
            'vdd_enabled': v.get('enabled'), 'vdd_state': v.get('state'),
            'nodes': [{'id': n.get('id'), 'problem': n.get('problem'), 'status': n.get('status')} for n in (v.get('node') or [])]}

def wait_for(fn, timeout, step=0.4):
    t0 = time.time()
    while time.time() - t0 < timeout:
        v = fn()
        if v: return v
        time.sleep(step)
    return None

def enable_node_ps():
    cmd = "Enable-PnpDevice -InstanceId '%s' -Confirm:$false -ErrorAction Stop | Out-Null; (Get-PnpDevice -InstanceId '%s').Status" % (NODE, NODE)
    return run([PS, '-NoProfile', '-NonInteractive', '-Command', cmd], timeout=40)

def main():
    os.makedirs(OUT, exist_ok=True)
    open(LOG, 'w', encoding='utf-8').close()
    log('stage exe: %s sha256=%s' % (c.STAGE_EXE, c.sha256_file(c.STAGE_EXE)))
    apk_path = os.path.join(c.STAGE_DIR, 'dist', 'DroidExtend.apk')
    chk('stage_apk_is_3_2_2', os.path.isfile(apk_path) and c.sha256_file(apk_path) == '4f679f7bb6b2f418d043636079bb4e5f244eaebb8cc7f451da2735fa2de26d99', c.sha256_file(apk_path) if os.path.isfile(apk_path) else 'missing')
    chk('exe_is_3_2_2_final', c.sha256_file(c.STAGE_EXE) == '50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649', c.sha256_file(c.STAGE_EXE))
    stale = c.list_stage_processes()
    if stale:
        c.kill_stage_processes(log)
    for p in list_procs():
        if p['name'].lower() == 'droidextend.exe' and p['pid'] != os.getpid():
            log('WARN existing DroidExtend.exe pid=%d (will not kill user app)' % p['pid'])
    if not h.ensure_adb(log):
        chk('adb_ready', False, 'adb not ready')
        return finish()
    unlocked = h.ensure_unlocked(log)
    log('phone unlocked=%s' % unlocked)
    c.prepare_data_dir(DATA, {
        'mode': 'extend', 'fps': 60, 'width': 1920, 'height': 1080, 'hz': 60,
        'match_phone': False, 'encoder': 'h264_nvenc', 'backend': 'auto',
        'auto_stream': True, 'auto_stream_wait': 30, 'close_action': 'quit',
        'touch': False, 'notify': False, 'vdd_off_mode': 'deep', 'position': 'left',
        'log_verbose': True,
    })
    # 1) Disable the node to reproduce the cross-reboot disabled state.
    rc, out, err = run([PNPUTIL, '/disable-device', NODE], timeout=30)
    log('pre-disable pnputil rc=%d out=%s err=%s' % (rc, out.strip().replace('\n', ' ')[:200], err.strip()[:120]))
    time.sleep(0.8)
    st0 = summ(display_status())
    log('pre status: ' + json.dumps(st0, ensure_ascii=False))
    chk('pre_node_disabled', st0['vdd_enabled'] is False and st0['ours'] == 0 and any(n['problem'] == 22 for n in st0['nodes']), json.dumps(st0, ensure_ascii=False))
    base_procs = list_procs(); base_wins = list_windows()
    log('audit baseline: procs=%d visible_windows=%d' % (len(base_procs), len(base_wins)))
    audit = Audit(base_procs, base_wins); audit.start()
    t_launch = time.time()
    proc = subprocess.Popen([c.STAGE_EXE, '--data-dir', DATA, '--stream'], cwd=c.STAGE_DIR,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    log('launched elevated GUI pid=%d' % proc.pid)
    timeline = {'launch': t_launch}
    # 2) Wait for fallback log + stream start + first frame.
    pats = {
        'fallback_logged': 'pnputil 没能切换设备状态，改用 PowerShell 再试一次。',
        'stream_started': '=== 投屏已开始：extend 1920x1080@60',
        'first_frame': '手机: first frame rendered to the surface',
        'native_started': 'native 采集已开始 1920x1080@60',
        'stats': '采集 60 fps',
    }
    seen = {}
    def poll_log():
        text = c.readlog(DATA)
        for k, needle in pats.items():
            if k not in seen and needle in text:
                seen[k] = time.time() - t_launch
                log('log seen %s at +%.1fs' % (k, seen[k]))
        return all(k in seen for k in ('stream_started', 'first_frame', 'stats'))
    ok = wait_for(poll_log, 90, 0.5)
    timeline['log_seen'] = seen
    text = c.readlog(DATA)
    chk('node_auto_reenabled', ('虚拟屏已重新启用' in text) or ('fallback_logged' in seen), 'reenabled by product (fallback_used=%s)' % ('fallback_logged' in seen))
    chk('stream_started_extend', 'stream_started' in seen, seen.get('stream_started'))
    chk('phone_first_frame_rendered', 'first_frame' in seen, seen.get('first_frame'))
    chk('native_capture_started', 'native_started' in seen, seen.get('native_started'))
    chk('host_stats_seen', 'stats' in seen, seen.get('stats'))
    chk('no_enable_failure_message', '驱动操作没有成功' not in text and '准备拓展屏失败' not in text, '')
    # 3) Window + status during stream.
    win = wait_for(lambda: next((w for w in list_windows() if w['cls'] == 'Window Class' and w['title'] == 'DroidExtend'), None), 20, 0.4)
    chk('gui_window_visible', win is not None, json.dumps(win, ensure_ascii=False) if win else 'none')
    st1 = summ(display_status())
    log('stream status: ' + json.dumps(st1, ensure_ascii=False))
    chk('vdd_enabled_in_stream', st1['vdd_enabled'] is True and any(n['problem'] == 0 for n in st1['nodes']), json.dumps(st1, ensure_ascii=False))
    chk('extend_display_attached', st1['ours'] == 1 and st1['monitors'] == 2 and st1['state'] == 'ready', json.dumps(st1, ensure_ascii=False))
    # screenshots
    try:
        host_png = os.path.join(OUT, 'host-extend.png')
        ImageGrab.grab().save(host_png)
        log('host screenshot saved: %s' % host_png)
    except Exception as e:
        log('host screenshot failed: %s' % e)
    try:
        p = subprocess.run([c.ADB, '-s', c.SERIAL, 'exec-out', 'screencap', '-p'], capture_output=True, timeout=30)
        phone_png = os.path.join(OUT, 'phone-extend.png')
        with open(phone_png, 'wb') as f: f.write(p.stdout)
        log('phone screenshot saved: %s (%d B) rc=%d' % (phone_png, len(p.stdout), p.returncode))
        chk('phone_screenshot_saved', p.returncode == 0 and len(p.stdout) > 100000 and p.stdout[:4] == b'\x89PNG', len(p.stdout))
    except Exception as e:
        chk('phone_screenshot_saved', False, str(e))
    # 4) audit windows/procs during stream
    time.sleep(1.5)
    snap = audit.snap()
    chk('no_visible_console_windows', not snap['bad_windows'], json.dumps(snap['bad_windows'][:3], ensure_ascii=False))
    chk('no_shell_child_processes', not snap['bad_procs'], json.dumps(snap['bad_procs'][:3], ensure_ascii=False))
    log('audit: samples=%d win_samples=%d seen=%s' % (snap['samples'], snap['win_samples'], [s['name'] for s in snap['seen']]))
    # 5) graceful close
    if win:
        u32.PostMessageW(win['hwnd'], 0x0010, 0, 0)  # WM_CLOSE
        t_close = time.time()
        try:
            proc.wait(timeout=20)
            exit_code = proc.returncode
        except subprocess.TimeoutExpired:
            exit_code = None
        close_secs = time.time() - t_close
        log('WM_CLOSE sent; exit_code=%s in %.1fs' % (exit_code, close_secs))
        chk('graceful_exit', exit_code == 0, 'rc=%s %.1fs' % (exit_code, close_secs))
    else:
        exit_code = None; close_secs = -1
        chk('graceful_exit', False, 'no window')
    audit.stop_evt.set()
    text = c.readlog(DATA)
    tail_lines = [ln for ln in text.splitlines() if ln.strip()][-16:]
    chk('clean_shutdown_log', '收尾完成，退出。' in text and '会话已停止' in text, ' | '.join(tail_lines[-4:])[:400])
    chk('deep_disabled_node_logged', '退出前把虚拟显示器设备节点禁用了' in text or '设备节点已禁用' in text, '')
    time.sleep(0.8)
    st2 = summ(display_status())
    log('after status: ' + json.dumps(st2, ensure_ascii=False))
    chk('vdd_released_after_quit', st2['ours'] == 0 and st2['monitors'] == 1, json.dumps(st2, ensure_ascii=False))
    chk('node_disabled_after_deep_quit', st2['vdd_enabled'] is False, json.dumps(st2, ensure_ascii=False))
    # 6) leave the machine usable: re-enable node via PowerShell (same path the product uses)
    rc, out, err = enable_node_ps()
    log('cleanup Enable-PnpDevice rc=%d out=%s err=%s' % (rc, out.strip()[:120], err.strip()[:160]))
    time.sleep(0.8)
    st3 = summ(display_status())
    log('cleanup status: ' + json.dumps(st3, ensure_ascii=False))
    chk('cleanup_node_reenabled', st3['vdd_enabled'] is True and any(n['problem'] == 0 for n in st3['nodes']), json.dumps(st3, ensure_ascii=False))
    write_json(RESULT, {'checks': CHECKS, 'timeline': timeline, 'statuses': {'pre': st0, 'stream': st1, 'after': st2, 'cleanup': st3},
                        'audit': snap, 'log_tail': tail_lines, 'launcher_pid': proc.pid, 'exit_code': exit_code,
                        'close_seconds': round(close_secs, 2), 'exe_sha256': c.sha256_file(c.STAGE_EXE),
                        'started_at': time.strftime('%Y-%m-%d %H:%M:%S', time.localtime(start_ts)),
                        'finished_at': time.strftime('%Y-%m-%d %H:%M:%S', time.localtime())})
    return finish()

def write_json(path, obj):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w', encoding='utf-8') as f:
        json.dump(obj, f, ensure_ascii=False, indent=2)

def finish():
    passed = sum(1 for x in CHECKS if x['ok'])
    log('RESULT %d/%d PASS' % (passed, len(CHECKS)))
    print('PROBE_DONE %d/%d' % (passed, len(CHECKS)))
    sys.exit(0 if passed == len(CHECKS) else 2)

if __name__ == '__main__':
    try:
        main()
    except Exception as e:
        import traceback
        log('FATAL ' + traceback.format_exc())
        write_json(RESULT, {'checks': CHECKS, 'fatal': traceback.format_exc()})
        try: enable_node_ps()
        except Exception: pass
        sys.exit(3)
