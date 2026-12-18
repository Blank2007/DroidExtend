import ctypes, os, subprocess, sys, time
from ctypes import wintypes
try:
    ctypes.windll.shcore.SetProcessDpiAwareness(2)
except Exception:
    pass
user32 = ctypes.windll.user32
user32.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
user32.FindWindowW.restype = wintypes.HWND
user32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
SendMessageTimeoutW = user32.SendMessageTimeoutW
SendMessageTimeoutW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM, wintypes.UINT, wintypes.UINT, ctypes.POINTER(ctypes.c_size_t)]
SendMessageTimeoutW.restype = ctypes.c_ssize_t
BASE = r'D:\probe_test\stage7\shell-smoke'
EXE = os.path.join(BASE, 'dx-shell-smoke.exe')
LOG = os.path.join(BASE, 'smoke_session.log')
env = os.environ.copy()
env['DX_SMOKE_LOG'] = LOG
env['DX_SMOKE_DATA'] = os.path.join(BASE, 'data')
env['DX_SMOKE_STREAM'] = '1'
env.pop('DX_SMOKE_CLOSE', None)
try: os.remove(LOG)
except FileNotFoundError: pass
p = subprocess.Popen([EXE], env=env, cwd=BASE)
hwnd = 0
t0 = time.time()
while time.time() - t0 < 12:
    hwnd = user32.FindWindowW(None, 'DroidExtend')
    if hwnd: break
    time.sleep(0.1)
print('window_found=%s in %.2fs' % (bool(hwnd), time.time()-t0))
time.sleep(5.5)
log = open(LOG, encoding='utf-8', errors='replace').read()
print('autoStream_logged=', 'act autoStream' in log, 'autoStream_result_logged=', 'autoStream result' in log)
print('tray_logged=', 'tray icon ready' in log)
hook = user32.FindWindowW('DroidExtendSessionHookWindow', None)
trayw = user32.FindWindowW('DroidExtendTrayWindow', None)
print('hook_hwnd=', hook, 'tray_hwnd=', trayw)
res = ctypes.c_size_t(0)
ok = SendMessageTimeoutW(hook, 0x0011, 0, 0, 2, 3000, ctypes.byref(res))
print('WM_QUERYENDSESSION send_ok=', ok, 'lresult=', res.value, '(expect 1)')
time.sleep(0.3)
user32.PostMessageW(hook, 0x0016, 1, 0)  # WM_ENDSESSION wParam=TRUE
try:
    code = p.wait(timeout=8)
    print('exit_code=', code, 'after %.2fs' % (time.time()-t0))
except subprocess.TimeoutExpired:
    print('NO EXIT after WM_ENDSESSION -> FAIL'); p.kill(); code = -1
final = open(LOG, encoding='utf-8', errors='replace').read()
print(final)
passed = (code == 0 and 'shutdown requested: PowerOff' in final and 'shutdown reason=PowerOff' in final and 'act autoStream' in final and 'tray icon ready' in final and res.value == 1 and hook != 0 and trayw != 0)
print('RESULT', 'PASS' if passed else 'FAIL')