import ctypes, ctypes.wintypes as wt, json, os, shutil, subprocess, sys, time, hashlib, io
from pathlib import Path
from PIL import Image, ImageGrab

BASE = Path(r'D:\probe_test\stage15\act')
APP = BASE / 'app'
SRC_EXE = Path(r'D:\dsh projects\droid-extend\dist\dx-app-3.2.1.exe')
ICO = Path(r'D:\dsh projects\droid-extend\DroidExtend.ico')
SUFFIX = 'act'

user32 = ctypes.WinDLL('user32', use_last_error=True)
gdi32 = ctypes.WinDLL('gdi32', use_last_error=True)
kernel32 = ctypes.WinDLL('kernel32', use_last_error=True)

user32.SendMessageW.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_size_t, ctypes.c_ssize_t]
user32.SendMessageW.restype = ctypes.c_ssize_t
user32.GetClassLongPtrW.argtypes = [ctypes.c_void_p, ctypes.c_int]
user32.GetClassLongPtrW.restype = ctypes.c_void_p
user32.LoadIconW.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
user32.LoadIconW.restype = ctypes.c_void_p
user32.GetIconInfo.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
user32.GetIconInfo.restype = wt.BOOL
user32.GetDC.argtypes = [ctypes.c_void_p]
user32.GetDC.restype = ctypes.c_void_p
user32.ReleaseDC.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
user32.IsWindowVisible.argtypes = [ctypes.c_void_p]
user32.IsWindowVisible.restype = wt.BOOL
user32.IsIconic.argtypes = [ctypes.c_void_p]
user32.IsIconic.restype = wt.BOOL
user32.GetWindowRect.argtypes = [ctypes.c_void_p, ctypes.POINTER(wt.RECT)]
user32.GetWindowRect.restype = wt.BOOL
user32.PostMessageW.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_size_t, ctypes.c_ssize_t]
user32.PostMessageW.restype = wt.BOOL

def find_window_for_pid(pid):
    found = []
    @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def cb(hwnd, lp):
        p = wt.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(p))
        if p.value == pid:
            cls = ctypes.create_unicode_buffer(128)
            user32.GetClassNameW(hwnd, cls, 128)
            if cls.value == 'Window Class':
                found.append(hwnd)
        return True
    user32.EnumWindows(cb, 0)
    return found[0] if found else None

def window_rect(hwnd):
    r = wt.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(r))
    return [r.left, r.top, r.right, r.bottom]

def icon_pixels(hicon, size):
    if not hicon:
        return None
    class ICONINFO(ctypes.Structure):
        _fields_ = [('fIcon', wt.BOOL), ('xHotspot', wt.DWORD), ('yHotspot', wt.DWORD), ('hbmMask', ctypes.c_void_p), ('hbmColor', ctypes.c_void_p)]
    ii = ICONINFO()
    if not user32.GetIconInfo(ctypes.c_void_p(hicon), ctypes.byref(ii)):
        return {'error': 'GetIconInfo failed %d' % ctypes.get_last_error()}
    hbm = ii.hbmColor
    if not hbm:
        return {'error': 'no color bitmap', 'mono': True}
    class BITMAPINFOHEADER(ctypes.Structure):
        _fields_ = [('biSize', wt.DWORD), ('biWidth', wt.LONG), ('biHeight', wt.LONG), ('biPlanes', wt.WORD), ('biBitCount', wt.WORD), ('biCompression', wt.DWORD), ('biSizeImage', wt.DWORD), ('biXPelsPerMeter', wt.LONG), ('biYPelsPerMeter', wt.LONG), ('biClrUsed', wt.DWORD), ('biClrImportant', wt.DWORD)]
    class BITMAPINFO(ctypes.Structure):
        _fields_ = [('bmiHeader', BITMAPINFOHEADER), ('bmiColors', wt.DWORD * 3)]
    bi = BITMAPINFO()
    bi.bmiHeader.biSize = ctypes.sizeof(BITMAPINFOHEADER)
    bi.bmiHeader.biWidth = size
    bi.bmiHeader.biHeight = -size
    bi.bmiHeader.biPlanes = 1
    bi.bmiHeader.biBitCount = 32
    bi.bmiHeader.biCompression = 0
    buf = (ctypes.c_ubyte * (size * size * 4))()
    hdc = user32.GetDC(None)
    gdi32.GetDIBits.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_uint, ctypes.c_uint, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_uint]
    gdi32.GetDIBits.restype = ctypes.c_int
    n = gdi32.GetDIBits(hdc, ctypes.c_void_p(hbm), 0, size, buf, ctypes.byref(bi), 0)
    user32.ReleaseDC(None, hdc)
    gdi32.DeleteObject(ctypes.c_void_p(ii.hbmMask))
    gdi32.DeleteObject(ctypes.c_void_p(hbm))
    if n != size:
        return {'error': 'GetDIBits %d' % n}
    raw = bytes(buf)
    rgba = bytearray(size * size * 4)
    for i in range(0, len(raw), 4):
        b, g, r, a = raw[i], raw[i+1], raw[i+2], raw[i+3]
        rgba[i] = r; rgba[i+1] = g; rgba[i+2] = b; rgba[i+3] = a
    img = Image.frombytes('RGBA', (size, size), bytes(rgba))
    return {'rgba_sha256': hashlib.sha256(bytes(rgba)).hexdigest(), 'rgb_sha256': hashlib.sha256(bytes(rgba[i] for i in range(len(rgba)) if i % 4 != 3)).hexdigest(), 'img': img, 'nonzero_alpha': sum(1 for i in range(3, len(rgba), 4) if rgba[i] > 0)}

def ico_pixels(size):
    im = Image.open(ICO)
    try:
        frame = im.ico.getimage((size, size))
    except Exception:
        frame = im
    frame = frame.convert('RGBA')
    rgba = frame.tobytes()
    return {'rgba_sha256': hashlib.sha256(rgba).hexdigest(), 'rgb_sha256': hashlib.sha256(bytes(rgba[i] for i in range(len(rgba)) if i % 4 != 3)).hexdigest(), 'img': frame}

def wait_until(fn, timeout, interval=0.05):
    end = time.time() + timeout
    while time.time() < end:
        v = fn()
        if v:
            return v
        time.sleep(interval)
    return None

def main():
    if BASE.exists():
        shutil.rmtree(BASE, ignore_errors=True)
    APP.mkdir(parents=True)
    exe = APP / 'DroidExtend.exe'
    shutil.copy2(SRC_EXE, exe)
    settings = {'mode': 'mirror', 'fps': 60, 'close_action': 'tray', 'tray_on_close': True, 'check_updates': False, 'language': 'zh', 'privacy_accepted': '1', 'log_verbose': True, 'notify': False, 'auto_stream': False}
    (APP / 'settings.json').write_text(json.dumps(settings, ensure_ascii=False, indent=2), encoding='utf-8')
    env = dict(os.environ)
    env['DX_INSTANCE_SUFFIX'] = SUFFIX
    env['DX_TEST_AUTO_QUIT_MS'] = '45000'
    env.pop('DX_NO_ELEVATE', None)
    checks = {}
    out1 = open(BASE / 'first-stdout.log', 'wb')
    err1 = open(BASE / 'first-stderr.log', 'wb')
    t0 = time.time()
    p1 = subprocess.Popen([str(exe), '--no-elevate', '--data-dir', str(APP)], cwd=str(APP), env=env, stdout=out1, stderr=err1)
    print('first pid', p1.pid)
    hwnd = wait_until(lambda: find_window_for_pid(p1.pid), 20)
    checks['first_window_found'] = hwnd is not None
    if not hwnd:
        print('NO WINDOW; log:', (APP / 'DroidExtend.log').read_text(encoding='utf-8', errors='replace')[-2000:] if (APP / 'DroidExtend.log').exists() else 'no log')
        p1.kill(); return 1
    vol = wait_until(lambda: user32.IsWindowVisible(hwnd), 10)
    print('hwnd', hex(hwnd), 'visible', bool(vol), 'rect', window_rect(hwnd), 't=%.2f' % (time.time()-t0))
    checks['first_visible'] = bool(vol)
    time.sleep(0.8)
    sm = user32.SendMessageW(hwnd, 0x007F, 0, 0)
    bg = user32.SendMessageW(hwnd, 0x007F, 1, 0)
    cls_sm = user32.GetClassLongPtrW(hwnd, -34)
    cls_bg = user32.GetClassLongPtrW(hwnd, -14)
    print('WM_GETICON small=%#x big=%#x class small=%#x big=%#x' % (sm or 0, bg or 0, cls_sm or 0, cls_bg or 0))
    default_icon = user32.LoadIconW(None, ctypes.c_void_p(32512))
    print('default app icon handle %#x' % (default_icon or 0))
    for label, handle, size in [('wm_small', sm, 16), ('wm_big', bg, 32), ('default_small', default_icon, 16)]:
        try:
            px = icon_pixels(handle, size)
        except Exception as e:
            px = {'error': repr(e)}
        if 'img' in px:
            px['img'].save(BASE / ('icon-%s.png' % label))
            del px['img']
        print(label, json.dumps(px, ensure_ascii=False))
        checks['icon_' + label] = px
    exp32 = ico_pixels(32)
    exp32['img'].save(BASE / 'ico-32.png')
    del exp32['img']
    exp16 = ico_pixels(16)
    exp16['img'].save(BASE / 'ico-16.png')
    del exp16['img']
    print('expected 32', json.dumps(exp32)); print('expected 16', json.dumps(exp16))
    checks['icon_expected_32'] = exp32; checks['icon_expected_16'] = exp16
    checks['window_icon_matches_ico_rgb'] = (checks['icon_wm_big'].get('rgb_sha256') == exp32['rgb_sha256']) if isinstance(checks.get('icon_wm_big'), dict) else False
    checks['window_icon_matches_ico_rgba'] = (checks['icon_wm_big'].get('rgba_sha256') == exp32['rgba_sha256']) if isinstance(checks.get('icon_wm_big'), dict) else False
    checks['window_icon_not_default'] = (checks.get('icon_wm_big', {}).get('rgb_sha256') != checks.get('icon_default_small', {}).get('rgb_sha256')) and checks.get('icon_wm_big', {}).get('rgb_sha256') is not None
    ImageGrab.grab().save(BASE / 'desktop-1-visible.png')
    # hide to tray via WM_CLOSE (close_action=tray)
    user32.PostMessageW(hwnd, 0x0010, 0, 0)
    hidden = wait_until(lambda: (not user32.IsWindowVisible(hwnd)) and (p1.poll() is None), 8)
    print('hidden to tray:', bool(hidden), 'alive:', p1.poll() is None, 't=%.2f' % (time.time()-t0))
    checks['hidden_to_tray'] = bool(hidden)
    checks['alive_after_hide'] = p1.poll() is None
    time.sleep(0.6)
    ImageGrab.grab().save(BASE / 'desktop-2-hidden.png')
    # second instance, launched like the shortcut (no --no-elevate) but with same test suffix
    env2 = dict(env)
    env2['DX_TEST_AUTO_QUIT_MS'] = '12000'
    out2 = open(BASE / 'second-stdout.log', 'wb')
    err2 = open(BASE / 'second-stderr.log', 'wb')
    t2 = time.time()
    p2 = subprocess.Popen([str(exe), '--data-dir', str(APP)], cwd=str(APP), env=env2, stdout=out2, stderr=err2)
    print('second pid', p2.pid)
    rc2 = p2.wait(timeout=15)
    dt2 = time.time() - t2
    print('second exit', rc2, 'in %.2fs' % dt2)
    checks['second_exit_code'] = rc2
    checks['second_exit_seconds'] = round(dt2, 2)
    shown = wait_until(lambda: user32.IsWindowVisible(hwnd), 6)
    rect2 = window_rect(hwnd)
    print('after second: visible', bool(shown), 'rect', rect2, 'alive', p1.poll() is None, 't=%.2f' % (time.time()-t0))
    checks['reactivated_visible'] = bool(shown)
    checks['reactivated_rect'] = rect2
    checks['first_alive_after_activate'] = p1.poll() is None
    time.sleep(0.8)
    ImageGrab.grab().save(BASE / 'desktop-3-reactivated.png')
    # wait for the auto-quit hook (45s from launch)
    try:
        rc1 = p1.wait(timeout=60)
    except subprocess.TimeoutExpired:
        p1.kill(); rc1 = -999
    print('first exit', rc1, 't=%.2f' % (time.time()-t0))
    checks['first_exit_code'] = rc1
    checks['first_graceful_auto_quit'] = rc1 == 0
    log = (APP / 'DroidExtend.log').read_text(encoding='utf-8', errors='replace') if (APP / 'DroidExtend.log').exists() else ''
    (BASE / 'DroidExtend.log').write_text(log, encoding='utf-8')
    checks['log_has_start'] = ('DroidExtend v3.2.1 启动' in log)
    checks['log_has_hidden'] = ('window hidden to tray' in log)
    checks['log_has_shown'] = ('window shown from tray' in log)
    checks['log_has_clean_exit'] = ('收尾完成，退出。' in log)
    print('log lines:', len(log.splitlines()))
    for line in log.splitlines():
        if any(k in line for k in ('启动', 'tray', '窗口', '收尾', '激活', 'window')):
            print('  LOG:', line)
    print('second stdout:', (BASE/'second-stdout.log').read_text(encoding='utf-8', errors='replace')[:500])
    print('second stderr:', (BASE/'second-stderr.log').read_text(encoding='utf-8', errors='replace')[:500])
    ok = all([checks.get('first_window_found'), checks.get('first_visible'), checks.get('window_icon_matches_ico_rgb'), checks.get('window_icon_not_default'), checks.get('hidden_to_tray'), checks.get('alive_after_hide'), checks.get('second_exit_code') == 0, checks.get('reactivated_visible'), checks.get('first_graceful_auto_quit'), checks.get('log_has_hidden'), checks.get('log_has_shown'), checks.get('log_has_clean_exit')])
    checks['all_ok'] = ok
    (BASE / 'result.json').write_text(json.dumps(checks, ensure_ascii=False, indent=2), encoding='utf-8')
    print('ALL_OK', ok)
    return 0 if ok else 2

if __name__ == '__main__':
    sys.exit(main())
