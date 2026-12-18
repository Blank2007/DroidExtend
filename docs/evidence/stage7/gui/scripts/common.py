import ctypes, os, subprocess, sys, time, json
from ctypes import wintypes
try:
    ctypes.windll.shcore.SetProcessDpiAwareness(2)
except Exception:
    pass
from PIL import ImageGrab
BASE = r'D:\probe_test\stage7\dx-app-gui'
EXE = os.path.join(BASE, 'dx-app.exe')
user32 = ctypes.windll.user32
user32.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
user32.FindWindowW.restype = wintypes.HWND
user32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
SendMessageTimeoutW = user32.SendMessageTimeoutW
SendMessageTimeoutW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM, wintypes.UINT, wintypes.UINT, ctypes.POINTER(ctypes.c_size_t)]
SendMessageTimeoutW.restype = ctypes.c_ssize_t
class RECT(ctypes.Structure):
    _fields_ = [('l', ctypes.c_long), ('t', ctypes.c_long), ('r', ctypes.c_long), ('b', ctypes.c_long)]
def rect(h):
    r = RECT(); user32.GetWindowRect(h, ctypes.byref(r)); return (r.l, r.t, r.r, r.b)
def top(h):
    user32.SetWindowPos(h, -1, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0040); user32.BringWindowToTop(h); user32.SetForegroundWindow(h); time.sleep(0.4)
def click(h, rx, ry):
    top(h); l, t, _, _ = rect(h)
    user32.SetCursorPos(l + rx, t + ry); time.sleep(0.25)
    user32.mouse_event(2, 0, 0, 0, 0); time.sleep(0.1); user32.mouse_event(4, 0, 0, 0, 0); time.sleep(0.2)
def shot(h, name):
    top(h); l, t, r, b = rect(h); ImageGrab.grab(bbox=(l, t, r, b)).save(os.path.join(BASE, name))
def find(timeout=12):
    t0 = time.time()
    while time.time() - t0 < timeout:
        h = user32.FindWindowW(None, 'DroidExtend')
        if h: return h
        time.sleep(0.1)
    return 0
def data_dir(name):
    d = os.path.join(BASE, name)
    os.makedirs(d, exist_ok=True)
    return d
def readlog(d):
    try: return open(os.path.join(d, 'DroidExtend.log'), encoding='utf-8', errors='replace').read()
    except OSError: return ''
def settings(d):
    p = os.path.join(d, 'settings.json')
    return json.load(open(p, encoding='utf-8')) if os.path.exists(p) else {}
def clean_log(d):
    p = os.path.join(d, 'DroidExtend.log')
    if os.path.exists(p):
        try: os.remove(p)
        except OSError: pass
def launch(d, extra=None):
    env = os.environ.copy(); env.pop('DROIDEXTEND_HOME', None)
    args = [EXE, 'gui', '--data-dir', d]
    if extra: args += extra
    return subprocess.Popen(args, env=env, cwd=BASE)
def hook_hwnd(): return user32.FindWindowW('DroidExtendSessionHookWindow', None)
def tray_hwnd(): return user32.FindWindowW('DroidExtendTrayWindow', None)
def send_end_session(exit_timeout=8):
    hook = hook_hwnd()
    res = ctypes.c_size_t(0)
    ok = SendMessageTimeoutW(hook, 0x0011, 0, 0, 2, 3000, ctypes.byref(res)) if hook else 0
    time.sleep(0.3)
    if hook: user32.PostMessageW(hook, 0x0016, 1, 0)
    return hook, ok, res.value
def visible(h): return bool(user32.IsWindowVisible(h))