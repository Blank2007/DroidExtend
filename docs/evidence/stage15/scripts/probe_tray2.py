import ctypes, ctypes.wintypes as wt, json, os, shutil, subprocess, sys, time
from pathlib import Path
from PIL import ImageGrab, Image
BASE = Path(r'D:\probe_test\stage15\tray2')
APP = BASE / 'app'
SRC_EXE = Path(r'D:\dsh projects\droid-extend\dist\dx-app-3.2.1.exe')
UIA = r'D:\probe_test\stage15\uia_open_overflow.ps1'
user32 = ctypes.WinDLL('user32', use_last_error=True)
user32.SendMessageW.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_size_t, ctypes.c_ssize_t]; user32.SendMessageW.restype = ctypes.c_ssize_t
user32.PostMessageW.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_size_t, ctypes.c_ssize_t]; user32.PostMessageW.restype = wt.BOOL
user32.IsWindowVisible.argtypes = [ctypes.c_void_p]; user32.IsWindowVisible.restype = wt.BOOL
def find_window_for_pid(pid):
    found = []
    @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def cb(hwnd, lp):
        p = wt.DWORD(); user32.GetWindowThreadProcessId(hwnd, ctypes.byref(p))
        if p.value == pid:
            cls = ctypes.create_unicode_buffer(128); user32.GetClassNameW(hwnd, cls, 128)
            if cls.value == 'Window Class': found.append(hwnd)
        return True
    user32.EnumWindows(cb, 0)
    return found[0] if found else None
def wait_until(fn, timeout, interval=0.05):
    end = time.time() + timeout
    while time.time() < end:
        v = fn()
        if v: return v
        time.sleep(interval)
    return None
def uia():
    r = subprocess.run(['powershell','-NoProfile','-ExecutionPolicy','Bypass','-File',UIA], capture_output=True, text=True, timeout=40)
    return r.stdout.strip()
def main():
    if BASE.exists(): shutil.rmtree(BASE, ignore_errors=True)
    APP.mkdir(parents=True)
    exe = APP / 'DroidExtend.exe'; shutil.copy2(SRC_EXE, exe)
    settings = {'mode': 'mirror', 'fps': 60, 'close_action': 'tray', 'tray_on_close': True, 'check_updates': False, 'language': 'zh', 'privacy_accepted': '1', 'log_verbose': True, 'notify': False, 'auto_stream': False}
    (APP / 'settings.json').write_text(json.dumps(settings, ensure_ascii=False, indent=2), encoding='utf-8')
    env = dict(os.environ); env['DX_INSTANCE_SUFFIX'] = 'tray2'; env['DX_TEST_AUTO_QUIT_MS'] = '35000'; env.pop('DX_NO_ELEVATE', None)
    p = subprocess.Popen([str(exe), '--no-elevate', '--data-dir', str(APP)], cwd=str(APP), env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    hwnd = wait_until(lambda: find_window_for_pid(p.pid), 20)
    print('pid', p.pid, 'hwnd', hex(hwnd or 0))
    if not hwnd: p.kill(); return 1
    wait_until(lambda: user32.IsWindowVisible(hwnd), 10); time.sleep(0.5)
    user32.PostMessageW(hwnd, 0x0010, 0, 0)
    hidden = wait_until(lambda: not user32.IsWindowVisible(hwnd), 8)
    print('hidden', bool(hidden)); time.sleep(0.5)
    print('uia:', uia()[:300])
    time.sleep(0.6)
    ImageGrab.grab().save(BASE / '02-overflow-open.png')
    print('uia close:', uia()[:200])
    time.sleep(0.4)
    ImageGrab.grab().save(BASE / '03-overflow-closed.png')
    try: rc = p.wait(timeout=45)
    except subprocess.TimeoutExpired: p.kill(); rc = -999
    print('exit', rc)
    (BASE / 'result.json').write_text(json.dumps({'pid': p.pid, 'hidden': bool(hidden), 'exit': rc}, indent=2), encoding='utf-8')
    return 0
if __name__ == '__main__': sys.exit(main())
