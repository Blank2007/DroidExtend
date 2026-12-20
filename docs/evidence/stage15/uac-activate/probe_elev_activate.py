# -*- coding: utf-8 -*-
import ctypes, ctypes.wintypes as wt, hashlib, json, os, shutil, socket, subprocess, sys, time
from pathlib import Path
from PIL import ImageGrab

BASE = Path(r'D:\probe_test\stage15\act_elev')
APP = BASE / 'app'
SRC_EXE = Path(r'D:\dsh projects\droid-extend\dist\dx-app-3.2.1.exe')
TEMPLATE_SETTINGS = Path(r'D:\probe_test\stage15\act\app\settings.json')
SUFFIX = 'act_elev'
AUTO_QUIT_MS = 80000

user32 = ctypes.WinDLL('user32', use_last_error=True)
kernel32 = ctypes.WinDLL('kernel32', use_last_error=True)
advapi32 = ctypes.WinDLL('advapi32', use_last_error=True)
user32.IsWindowVisible.argtypes = [ctypes.c_void_p]; user32.IsWindowVisible.restype = wt.BOOL
user32.IsWindow.argtypes = [ctypes.c_void_p]; user32.IsWindow.restype = wt.BOOL
user32.GetWindowRect.argtypes = [ctypes.c_void_p, ctypes.POINTER(wt.RECT)]; user32.GetWindowRect.restype = wt.BOOL
user32.GetForegroundWindow.restype = ctypes.c_void_p
user32.GetWindowThreadProcessId.argtypes = [ctypes.c_void_p, ctypes.POINTER(wt.DWORD)]; user32.GetWindowThreadProcessId.restype = wt.DWORD
user32.GetClassNameW.argtypes = [ctypes.c_void_p, ctypes.c_wchar_p, ctypes.c_int]; user32.GetClassNameW.restype = ctypes.c_int
user32.GetWindowTextW.argtypes = [ctypes.c_void_p, ctypes.c_wchar_p, ctypes.c_int]; user32.GetWindowTextW.restype = ctypes.c_int

def admin(payload, timeout=40):
    s = socket.create_connection(('127.0.0.1', 47123), timeout=timeout)
    s.sendall((json.dumps(payload) + '\n').encode('utf-8'))
    buf = b''
    while True:
        chunk = s.recv(65536)
        if not chunk: break
        buf += chunk
    s.close()
    return json.loads(buf.decode('utf-8', errors='replace'))

def run_admin_py(script, args, timeout=40):
    return admin({'argv': [r'C:\Python314\python.exe', script] + list(args), 'cwd': r'D:\probe_test\stage15', 'timeout': timeout}, timeout=timeout + 10)

def find_windows(pid):
    found = []
    @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def cb(hwnd, lp):
        p = wt.DWORD(); user32.GetWindowThreadProcessId(hwnd, ctypes.byref(p))
        if p.value == pid:
            cls = ctypes.create_unicode_buffer(128); user32.GetClassNameW(hwnd, cls, 128)
            if cls.value == 'Window Class': found.append(hwnd)
        return True
    user32.EnumWindows(cb, 0)
    return found

def rect_of(hwnd):
    r = wt.RECT(); user32.GetWindowRect(hwnd, ctypes.byref(r)); return [r.left, r.top, r.right, r.bottom]

def is_elevated(pid):
    PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
    h = kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
    if not h: return None
    tok = ctypes.c_void_p()
    ok = advapi32.OpenProcessToken(ctypes.c_void_p(h), 0x0008, ctypes.byref(tok))
    res = None
    if ok:
        val = wt.DWORD(); n = wt.DWORD()
        o = advapi32.GetTokenInformation(tok, 20, ctypes.byref(val), 4, ctypes.byref(n))
        res = bool(val.value) if o else None
        kernel32.CloseHandle(tok)
    kernel32.CloseHandle(h)
    return res

def consent_pids():
    out = subprocess.run(['tasklist', '/FI', 'IMAGENAME eq consent.exe', '/FO', 'CSV', '/NH'], capture_output=True, text=True, errors='replace').stdout
    return [l for l in out.splitlines() if 'consent.exe' in l.lower()]

def wait_until(fn, timeout, interval=0.05):
    end = time.time() + timeout
    while time.time() < end:
        v = fn()
        if v: return v
        time.sleep(interval)
    return None

def shot(name):
    ImageGrab.grab(bbox=(0, 0, 2560, 1600)).save(str(BASE / name))

def main():
    if BASE.exists(): shutil.rmtree(BASE, ignore_errors=True)
    APP.mkdir(parents=True)
    exe = APP / 'DroidExtend.exe'
    shutil.copy2(SRC_EXE, exe)
    shutil.copy2(TEMPLATE_SETTINGS, APP / 'settings.json')
    result = {'steps': [], 'ok': True, 'consent_before': consent_pids()}
    def check(name, cond, detail=''):
        result['steps'].append({'name': name, 'ok': bool(cond), 'detail': str(detail)})
        if not cond: result['ok'] = False
        print(('PASS' if cond else 'FAIL'), name, detail)
    r = run_admin_py(r'D:\probe_test\stage15\elev_launch.py', [str(exe), str(APP), SUFFIX, str(AUTO_QUIT_MS)], timeout=20)
    check('elevated_launch_accepted', r.get('ok') and r.get('rc') == 0, r.get('out', '') + r.get('err', '')[:120])
    pid = int((r.get('out') or '0').strip().splitlines()[-1])
    result['pid'] = pid
    hwnd = wait_until(lambda: (find_windows(pid) or [None])[0], 25)
    check('window_created', bool(hwnd), hwnd)
    visible = wait_until(lambda: hwnd and user32.IsWindowVisible(hwnd), 15)
    check('window_visible_at_start', bool(visible))
    result['elevated'] = is_elevated(pid)
    check('primary_is_elevated', result['elevated'] is True, result['elevated'])
    rect0 = rect_of(hwnd) if hwnd else None
    result['rect_initial'] = rect0
    shot('elev-01-visible.png')
    # elevated WM_CLOSE -> hide to tray
    rc = run_admin_py(r'D:\probe_test\stage15\elev_close.py', [], timeout=15)
    check('elevated_close_posted', rc.get('ok') and rc.get('rc') == 0, (rc.get('out') or '') + (rc.get('err') or '')[:120])
    hidden = wait_until(lambda: not user32.IsWindowVisible(hwnd), 10)
    alive = user32.IsWindow(hwnd) and is_elevated(pid)
    check('hidden_to_tray_alive', bool(hidden) and bool(alive), f'hidden={hidden} alive={alive}')
    time.sleep(0.6)
    shot('elev-02-hidden.png')
    # launch second copy exactly like the desktop shortcut (non-elevated, 'gui' arg)
    consent_mid = consent_pids()
    t0 = time.time()
    env2 = dict(os.environ)
    env2['DX_INSTANCE_SUFFIX'] = SUFFIX
    proc = subprocess.run([str(exe), 'gui'], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=20, env=env2)
    dt = round(time.time() - t0, 3)
    result['second_instance'] = {'rc': proc.returncode, 'seconds': dt, 'stdout': proc.stdout.decode('utf-8', 'replace')[:200], 'stderr': proc.stderr.decode('utf-8', 'replace')[:200]}
    check('second_instance_exits_zero', proc.returncode == 0, f'rc={proc.returncode} dt={dt}s')
    check('second_instance_fast_no_uac', dt < 5.0, f'{dt}s')
    shown = wait_until(lambda: user32.IsWindowVisible(hwnd), 8)
    check('window_reactivated', bool(shown))
    time.sleep(0.5)
    rect1 = rect_of(hwnd) if hwnd else None
    result['rect_after'] = rect1
    check('rect_preserved', rect0 == rect1, f'{rect0} -> {rect1}')
    fg = user32.GetForegroundWindow()
    result['foreground_after'] = fg
    check('window_foreground', fg == hwnd, hex(fg or 0))
    result['consent_after_second'] = consent_pids()
    check('no_new_uac_prompt', result['consent_after_second'] == consent_mid, str(result['consent_after_second']))
    shot('elev-03-reactivated.png')
    # wait for auto quit
    gone = wait_until(lambda: not user32.IsWindow(hwnd) or not is_elevated(pid), AUTO_QUIT_MS / 1000 + 20, 0.5)
    time.sleep(1.0)
    out = subprocess.run(['tasklist', '/FI', f'PID eq {pid}', '/FO', 'CSV', '/NH'], capture_output=True, text=True, errors='replace').stdout
    check('auto_quit_graceful', ('DroidExtend' not in out), out.strip()[:120])
    log_path = APP / 'DroidExtend.log'
    log_text = log_path.read_text(encoding='utf-8', errors='replace') if log_path.exists() else ''
    result['log_tail'] = log_text.splitlines()[-16:]
    check('log_hidden_to_tray', 'window hidden to tray' in log_text)
    check('log_shown_from_tray', 'window shown from tray' in log_text)
    check('log_clean_shutdown', '收尾完成，退出。' in log_text)
    result['consent_total'] = consent_pids()
    check('no_uac_at_all', result['consent_before'] == [] and result['consent_total'] == [], str(result['consent_total']))
    (BASE / 'result.json').write_text(json.dumps(result, ensure_ascii=False, indent=2), encoding='utf-8')
    passed = sum(1 for s in result['steps'] if s['ok'])
    print(f'SUMMARY {passed}/{len(result["steps"])} ALL_OK={result["ok"]}')
    sys.exit(0 if result['ok'] else 1)

if __name__ == '__main__':
    main()
