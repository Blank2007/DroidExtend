import ctypes, os, subprocess, sys, time
from ctypes import wintypes
from PIL import ImageGrab

try:
    ctypes.windll.shcore.SetProcessDpiAwareness(2)
except Exception:
    pass

PROBE = r'D:\probe_test\stage7\shell-smoke'
EXE = os.path.join(PROBE, 'dx-shell-smoke.exe')
LOG = os.path.join(PROBE, 'shell_smoke_log.txt')
DATA = os.path.join(PROBE, 'data')
SHOT = os.path.join(PROBE, 'shell_window.png')

user32 = ctypes.windll.user32
user32.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
user32.FindWindowW.restype = wintypes.HWND
user32.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
user32.SetForegroundWindow.argtypes = [wintypes.HWND]
user32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
user32.IsWindowVisible.argtypes = [wintypes.HWND]

def read_log():
    try:
        with open(LOG, 'r', encoding='utf-8', errors='replace') as f:
            return f.read()
    except OSError:
        return ''

env = dict(os.environ)
env['DX_SMOKE_LOG'] = LOG
env['DX_SMOKE_DATA'] = DATA
if os.path.exists(LOG): os.remove(LOG)
t0 = time.time()
p = subprocess.Popen([EXE], env=env, cwd=PROBE)
hwnd = 0
for _ in range(100):
    hwnd = user32.FindWindowW(None, 'DroidExtend')
    if hwnd:
        break
    if p.poll() is not None:
        break
    time.sleep(0.1)
print('window_found=%s elapsed=%.2fs' % (bool(hwnd), time.time() - t0))
if not hwnd:
    print('LOG:\n' + read_log())
    p.kill()
    sys.exit(1)
rect = wintypes.RECT()
user32.GetWindowRect(hwnd, ctypes.byref(rect))
w, h = rect.right - rect.left, rect.bottom - rect.top
print('rect=(%d,%d)-(%d,%d) size=%dx%d visible=%s' % (rect.left, rect.top, rect.right, rect.bottom, w, h, bool(user32.IsWindowVisible(hwnd))))
user32.SetForegroundWindow(hwnd)
time.sleep(6.0)
try:
    img = ImageGrab.grab(bbox=(rect.left, rect.top, rect.right, rect.bottom))
    img.save(SHOT)
    print('screenshot_saved=%s size=%s' % (SHOT, img.size))
except Exception as e:
    print('screenshot_failed=%r' % (e,))
log = read_log()
print('--- log after 6s ---')
print(log)
# optional: click the primary modal button via coordinates passed as args
if len(sys.argv) >= 3:
    cx, cy = rect.left + int(sys.argv[1]), rect.top + int(sys.argv[2])
    user32.SetCursorPos.argtypes = [ctypes.c_int, ctypes.c_int]
    user32.SetForegroundWindow(hwnd)
    time.sleep(0.2)
    user32.SetCursorPos(cx, cy)
    time.sleep(0.2)
    user32.mouse_event(2, 0, 0, 0, 0)  # left down
    user32.mouse_event(4, 0, 0, 0, 0)  # left up
    time.sleep(1.5)
    img = ImageGrab.grab(bbox=(rect.left, rect.top, rect.right, rect.bottom))
    img.save(os.path.join(PROBE, 'shell_window_after_click.png'))
    print('--- log after click ---')
    print(read_log())
# close via WM_CLOSE
user32.PostMessageW(hwnd, 0x0010, 0, 0)
try:
    code = p.wait(timeout=10)
    print('exit_code=%s exit_time=%.2fs' % (code, time.time() - t0))
except subprocess.TimeoutExpired:
    print('TIMEOUT waiting for exit; killing')
    p.kill()
    code = None
print('--- final log ---')
print(read_log())
print('RESULT', 'PASS' if code == 0 and 'webview built' in read_log() and 'snapshot served' in read_log() else 'FAIL')
