import ctypes, os, subprocess, sys, time
from ctypes import wintypes
try:
    ctypes.windll.shcore.SetProcessDpiAwareness(2)
except Exception:
    pass
user32 = ctypes.windll.user32
BASE = r'D:\probe_test\stage7\shell-smoke'
EXE = os.path.join(BASE, 'dx-shell-smoke.exe')
LOG = os.path.join(BASE, 'smoke_single.log')
DATA = os.path.join(BASE, 'data')
env = os.environ.copy()
env['DX_SMOKE_LOG'] = LOG
env['DX_SMOKE_DATA'] = DATA
try: os.remove(LOG)
except FileNotFoundError: pass
p1 = subprocess.Popen([EXE], env=env, cwd=BASE)
hwnd = 0
t0 = time.time()
while time.time() - t0 < 12:
    hwnd = user32.FindWindowW(None, 'DroidExtend')
    if hwnd: break
    time.sleep(0.1)
print('instance1_hwnd=', hwnd, 'found_in=%.2fs' % (time.time()-t0))
time.sleep(1.0)
t1 = time.time()
p2 = subprocess.Popen([EXE], env=env, cwd=BASE)
try:
    rc2 = p2.wait(timeout=8)
    dt2 = time.time() - t1
    print('instance2_exit', rc2, 'in %.2fs' % dt2)
except subprocess.TimeoutExpired:
    print('instance2_STILL_RUNNING -> FAIL')
    p2.kill()
time.sleep(0.4)
hwnd_after = user32.FindWindowW(None, 'DroidExtend')
fg = user32.GetForegroundWindow()
print('window_after_second=', hwnd_after, 'foreground=', fg, 'was_iconic=', user32.IsIconic(hwnd))
user32.PostMessageW(hwnd, 0x0010, 0, 0)
try:
    rc1 = p1.wait(timeout=10)
except subprocess.TimeoutExpired:
    print('instance1_no_exit -> FAIL'); p1.kill(); rc1 = -1
print('instance1_exit', rc1)
print(open(LOG, encoding='utf-8', errors='replace').read())
ok = (hwnd != 0 and rc2 == 0 and dt2 < 5 and hwnd_after == hwnd and rc1 == 0)
print('RESULT', 'PASS' if ok else 'FAIL')