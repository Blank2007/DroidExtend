# -*- coding: utf-8 -*-
"""Shared helpers for stage11 3.0.1 GUI smoke and MINOR-1 probes (derived from stage10 common10.py)."""
import ctypes, hashlib, json, os, re, shutil, socket, subprocess, sys, time, uuid
from ctypes import wintypes
try:
    ctypes.windll.shcore.SetProcessDpiAwareness(2)
except Exception:
    pass
from PIL import ImageGrab

HOST_ROOT = r'D:\dsh projects\droid-extend'
S10_ROOT = r'D:\probe_test\droid-extend-s10'
BASE = r'D:\probe_test\stage11'
E2E_DIR = r'D:\probe_test\stage11-e2e'
STAGE_DIR = os.path.join(E2E_DIR, 'stage')
EVIDENCE_DIR = os.path.join(E2E_DIR, 'evidence')
STAGE_EXE = os.path.join(STAGE_DIR, 'DroidExtend.exe')
ADB_SERIAL_DEFAULT = 'd1de99c4'
ADB_CANDIDATES = [
    os.path.join(HOST_ROOT, 'tools', 'platform-tools', 'adb.exe'),
    os.path.join(S10_ROOT, 'tools', 'platform-tools', 'adb.exe'),
    r'D:\probe_test\stage7\dx-app-gui\tools\platform-tools\adb.exe',
    r'D:\probe_test\droid-extend\tools\platform-tools\adb.exe',
]
FFMPEG_CANDIDATES = [
    os.path.join(S10_ROOT, 'tools', 'ffmpeg', 'bin', 'ffmpeg.exe'),
    os.path.join(HOST_ROOT, 'tools', 'ffmpeg', 'bin', 'ffmpeg.exe'),
    r'D:\probe_test\stage7\dx-app-gui\tools\ffmpeg\bin\ffmpeg.exe',
    r'D:\probe_test\droid-extend\tools\ffmpeg\bin\ffmpeg.exe',
]
NATIVE_CANDIDATES = [
    os.path.join(S10_ROOT, 'tools', 'native', 'DroidCapture.exe'),
    os.path.join(HOST_ROOT, 'tools', 'native', 'DroidCapture.exe'),
]
APK_CANDIDATES = [
    os.path.join(HOST_ROOT, 'dist', 'DroidExtend.apk'),
    os.path.join(S10_ROOT, 'dist', 'DroidExtend.apk'),
]
EXE_CANDIDATES = [
    os.path.join(HOST_ROOT, 'dist', 'dx-app-3.0.1.exe'),
    os.path.join(S10_ROOT, 'dist', 'dx-app-3.0.0.exe'),
    os.path.join(S10_ROOT, 'dist', 'DroidExtend.exe'),
    os.path.join(BASE, 'dist', 'dx-app-3.0.0.exe'),
    os.path.join(BASE, 'dist', 'DroidExtend.exe'),
    os.path.join(HOST_ROOT, 'dist', 'dx-app-3.0.0.exe'),
    os.path.join(HOST_ROOT, 'dist', 'DroidExtend.exe'),
]

def find_adb():
    for p in ADB_CANDIDATES:
        if os.path.isfile(p):
            return p
    return 'adb'

ADB = find_adb()
SERIAL = ADB_SERIAL_DEFAULT

def sha256_file(path):
    h = hashlib.sha256()
    with open(path, 'rb') as f:
        for chunk in iter(lambda: f.read(1 << 20), b''):
            h.update(chunk)
    return h.hexdigest()

def now_iso():
    return time.strftime('%Y-%m-%dT%H:%M:%S+0800', time.localtime())

def write_json(path, obj):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tmp = path + '.tmp'
    with open(tmp, 'w', encoding='utf-8') as f:
        json.dump(obj, f, ensure_ascii=False, indent=2)
    os.replace(tmp, path)

def discover_exe(explicit=None):
    if explicit:
        if not os.path.isfile(explicit):
            raise SystemExit('exe not found: %s' % explicit)
        return os.path.abspath(explicit)
    env = os.environ.get('STAGE10_EXE', '').strip()
    if env and os.path.isfile(env):
        return os.path.abspath(env)
    for p in EXE_CANDIDATES:
        if os.path.isfile(p):
            return p
    raise SystemExit('no stage10 release exe found; pass --exe PATH')

def _first_existing(cands):
    for p in cands:
        if os.path.isfile(p):
            return p
    return None

def ensure_stage(exe_src, log=print):
    """Copy the release exe + installer-layout tools into the stage10 staging directory."""
    os.makedirs(STAGE_DIR, exist_ok=True)
    os.makedirs(os.path.join(STAGE_DIR, 'tools', 'ffmpeg', 'bin'), exist_ok=True)
    os.makedirs(os.path.join(STAGE_DIR, 'tools', 'native'), exist_ok=True)
    os.makedirs(os.path.join(STAGE_DIR, 'tools', 'platform-tools'), exist_ok=True)
    os.makedirs(os.path.join(STAGE_DIR, 'dist'), exist_ok=True)
    info = {'exe_src': exe_src, 'stage_dir': STAGE_DIR, 'copied_at': now_iso()}
    src_hash = sha256_file(exe_src)
    need = not os.path.isfile(STAGE_EXE) or sha256_file(STAGE_EXE) != src_hash
    if need:
        kill_stage_processes(log=log)
        time.sleep(0.5)
        shutil.copy2(exe_src, STAGE_EXE)
        info['exe_copied'] = True
    else:
        info['exe_copied'] = False
    info['exe_src_size'] = os.path.getsize(exe_src)
    info['exe_src_sha256'] = src_hash
    info['exe_stage_size'] = os.path.getsize(STAGE_EXE)
    info['exe_stage_sha256'] = sha256_file(STAGE_EXE)
    info['exe_stage_mtime'] = time.strftime('%Y-%m-%d %H:%M:%S', time.localtime(os.path.getmtime(STAGE_EXE)))
    # ffmpeg
    ff_dst = os.path.join(STAGE_DIR, 'tools', 'ffmpeg', 'bin', 'ffmpeg.exe')
    if not os.path.isfile(ff_dst):
        src = _first_existing(FFMPEG_CANDIDATES)
        if src:
            shutil.copy2(src, ff_dst)
            info['ffmpeg_src'] = src
        else:
            info['ffmpeg_missing'] = True
    # native capture helper
    nat_dst = os.path.join(STAGE_DIR, 'tools', 'native', 'DroidCapture.exe')
    src = _first_existing(NATIVE_CANDIDATES)
    if src and (not os.path.isfile(nat_dst) or os.path.getmtime(src) > os.path.getmtime(nat_dst)):
        shutil.copy2(src, nat_dst)
        info['native_src'] = src
    # adb + dlls
    adb_src = None
    for c in ADB_CANDIDATES:
        if os.path.isfile(c):
            adb_src = c
            break
    if adb_src:
        d = os.path.dirname(adb_src)
        dst = os.path.join(STAGE_DIR, 'tools', 'platform-tools')
        for name in os.listdir(d):
            if name.lower() in ('adb.exe', 'adbwinapi.dll', 'adbwinusbapi.dll', 'libwinpthread-1.dll'):
                sp = os.path.join(d, name)
                dp = os.path.join(dst, name)
                if os.path.isfile(sp) and (not os.path.isfile(dp) or os.path.getsize(dp) != os.path.getsize(sp)):
                    shutil.copy2(sp, dp)
        info['adb_src'] = adb_src
    # apk
    apk_dst = os.path.join(STAGE_DIR, 'dist', 'DroidExtend.apk')
    apk_cands = [q for q in APK_CANDIDATES if os.path.isfile(q)]
    apk_src = max(apk_cands, key=os.path.getmtime) if apk_cands else None
    if apk_src:
        info['apk_src'] = apk_src
        info['apk_src_mtime'] = time.strftime('%Y-%m-%d %H:%M:%S', time.localtime(os.path.getmtime(apk_src)))
    if apk_src and (not os.path.isfile(apk_dst) or os.path.getsize(apk_dst) != os.path.getsize(apk_src) or sha256_file(apk_dst) != sha256_file(apk_src)):
        shutil.copy2(apk_src, apk_dst)
        info['apk_copied'] = True
    if os.path.isfile(apk_dst):
        info['apk_size'] = os.path.getsize(apk_dst)
        info['apk_sha256'] = sha256_file(apk_dst)
    info['ffmpeg_present'] = os.path.isfile(ff_dst)
    info['native_present'] = os.path.isfile(nat_dst)
    info['adb_present'] = os.path.isfile(os.path.join(STAGE_DIR, 'tools', 'platform-tools', 'adb.exe'))
    info['files'] = {}
    for rel in ['DroidExtend.exe', r'tools\ffmpeg\bin\ffmpeg.exe', r'tools\native\DroidCapture.exe', r'tools\platform-tools\adb.exe', r'dist\DroidExtend.apk']:
        p = os.path.join(STAGE_DIR, rel)
        if os.path.isfile(p):
            info['files'][rel] = {'size': os.path.getsize(p), 'sha256': sha256_file(p)}
    log('stage prepared: exe=%s (%d B, %s)' % (STAGE_EXE, info['exe_stage_size'], info['exe_stage_sha256'][:16]))
    return info

# ---------------- adb ----------------
def run_cmd(argv, timeout=30, cwd=None, env=None):
    try:
        r = subprocess.run(argv, capture_output=True, timeout=timeout, cwd=cwd, env=env)
        return r.returncode, r.stdout.decode('utf-8', 'replace'), r.stderr.decode('utf-8', 'replace')
    except Exception as e:
        return -1, '', str(e)

def adb(args, timeout=30, serial=None):
    s = SERIAL if serial is None else serial
    argv = [ADB] + (['-s', s] if s else []) + list(args)
    return run_cmd(argv, timeout=timeout)

def adb_devices():
    rc, out, err = run_cmd([ADB, 'devices'], timeout=15)
    devs = []
    for line in out.splitlines()[1:]:
        parts = line.split()
        if len(parts) >= 2:
            devs.append({'serial': parts[0], 'state': parts[1]})
    return rc, devs, (out + err).strip()

def ping_admin():
    try:
        s = socket.create_connection(('127.0.0.1', 47123), 2)
        s.sendall(b'{"ping":1}\n')
        s.settimeout(2)
        data = s.recv(4096)
        s.close()
        return data.decode('utf-8', 'replace').strip()
    except Exception as e:
        return 'unavailable: %s' % e

def adb_shell(cmd, timeout=30):
    return adb(['shell', cmd], timeout=timeout)

def unlock_device(log=print):
    """Wake and dismiss keyguard; returns (unlocked, detail)."""
    detail = []
    unlocked = False
    for i in range(12):
        adb_shell('input keyevent KEYCODE_WAKEUP', timeout=10)
        adb_shell('wm dismiss-keyguard', timeout=10)
        time.sleep(0.5)
        rc, out, _ = adb_shell('dumpsys window | grep isKeyguardShowing', timeout=15)
        detail.append(out.strip()[:120])
        if 'isKeyguardShowing=false' in out:
            unlocked = True
            break
        adb_shell('input swipe 800 1400 800 400 200', timeout=10)
        time.sleep(0.5)
    log('unlock=%s (%d tries)' % (unlocked, len(detail)))
    return unlocked, detail[-3:]

def start_phone_app(log=print):
    adb_shell('am force-stop com.droidextend', timeout=15)
    time.sleep(0.3)
    rc, out, err = adb_shell('am start -n com.droidextend/.MainActivity', timeout=20)
    adb(['logcat', '-c'], timeout=15)
    time.sleep(0.8)
    log('phone app start rc=%s %s' % (rc, (out + err).strip()[:160]))
    return rc == 0 or 'Error' not in (out + err)

def logcat_dump(lines=600, timeout=20):
    rc, out, err = adb(['logcat', '-d', '-v', 'time', '-t', str(lines)], timeout=timeout)
    if rc != 0:
        return []
    keep = []
    for l in out.splitlines():
        if ('DroidExtend' in l or 'perf fps=' in l or 'first frame rendered' in l
                or 'dropped to keyframe' in l or 'StreamClient' in l or 'VideoDecoder' in l):
            keep.append(l)
    return keep

def logcat_clear():
    adb(['logcat', '-c'], timeout=15)

# ---------------- windows / GUI ----------------
user32 = ctypes.windll.user32
user32.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
user32.FindWindowW.restype = wintypes.HWND
user32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
user32.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, wintypes.UINT]
user32.SetWindowPos.restype = wintypes.BOOL
user32.ShowWindow.argtypes = [wintypes.HWND, ctypes.c_int]
user32.ShowWindow.restype = wintypes.BOOL
user32.SetForegroundWindow.argtypes = [wintypes.HWND]
user32.SetForegroundWindow.restype = wintypes.BOOL
user32.BringWindowToTop.argtypes = [wintypes.HWND]
user32.BringWindowToTop.restype = wintypes.BOOL
user32.GetForegroundWindow.restype = wintypes.HWND
user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
user32.GetWindowThreadProcessId.restype = wintypes.DWORD
user32.AttachThreadInput.argtypes = [wintypes.DWORD, wintypes.DWORD, wintypes.BOOL]
user32.AttachThreadInput.restype = wintypes.BOOL
user32.IsIconic.argtypes = [wintypes.HWND]
user32.IsIconic.restype = wintypes.BOOL
user32.GetWindowLongW.argtypes = [wintypes.HWND, ctypes.c_int]
user32.GetWindowLongW.restype = ctypes.c_long
SendMessageTimeoutW = user32.SendMessageTimeoutW
SendMessageTimeoutW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM, wintypes.UINT, wintypes.UINT, ctypes.POINTER(ctypes.c_size_t)]
SendMessageTimeoutW.restype = ctypes.c_ssize_t

class RECT(ctypes.Structure):
    _fields_ = [('l', ctypes.c_long), ('t', ctypes.c_long), ('r', ctypes.c_long), ('b', ctypes.c_long)]

def rect(h):
    r = RECT(); user32.GetWindowRect(h, ctypes.byref(r)); return (r.l, r.t, r.r, r.b)

def visible(h):
    return bool(user32.IsWindowVisible(h))

def top(h):
    """Raise the GUI above a full-screen browser (Chrome covers the desktop here)."""
    if not h or not user32.IsWindow(h):
        return False
    if user32.IsIconic(h):
        user32.ShowWindow(h, 9)
    user32.SetWindowPos(h, wintypes.HWND(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0040)
    fg = user32.GetForegroundWindow()
    tid_fg = user32.GetWindowThreadProcessId(fg, None) if fg else 0
    tid_me = ctypes.windll.kernel32.GetCurrentThreadId()
    attached = False
    if tid_fg and tid_fg != tid_me:
        attached = bool(user32.AttachThreadInput(tid_me, tid_fg, True))
    try:
        user32.BringWindowToTop(h)
        user32.SetForegroundWindow(h)
    finally:
        if attached:
            user32.AttachThreadInput(tid_me, tid_fg, False)
    time.sleep(0.35)
    return bool(user32.GetWindowLongW(h, -20) & 0x8)

def click(h, rx, ry):
    top(h); l, t, _, _ = rect(h)
    user32.SetCursorPos(int(l + rx), int(t + ry)); time.sleep(0.25)
    user32.mouse_event(2, 0, 0, 0, 0); time.sleep(0.1); user32.mouse_event(4, 0, 0, 0, 0); time.sleep(0.2)

def shot(h, path):
    """Capture the app window via PrintWindow (works when Chrome covers the desktop)."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    top(h)
    l, t, r, b = rect(h)
    w = r - l; hh = b - t
    if w > 0 and hh > 0:
        try:
            from PIL import Image
            gdi = ctypes.windll.gdi32
            user32.GetWindowDC.argtypes = [wintypes.HWND]; user32.GetWindowDC.restype = wintypes.HDC
            user32.PrintWindow.argtypes = [wintypes.HWND, wintypes.HDC, wintypes.UINT]; user32.PrintWindow.restype = wintypes.BOOL
            user32.ReleaseDC.argtypes = [wintypes.HWND, wintypes.HDC]
            gdi.CreateCompatibleDC.argtypes = [wintypes.HDC]; gdi.CreateCompatibleDC.restype = wintypes.HDC
            gdi.CreateCompatibleBitmap.argtypes = [wintypes.HDC, ctypes.c_int, ctypes.c_int]; gdi.CreateCompatibleBitmap.restype = wintypes.HBITMAP
            gdi.SelectObject.argtypes = [wintypes.HDC, wintypes.HGDIOBJ]; gdi.SelectObject.restype = wintypes.HGDIOBJ
            gdi.GetDIBits.argtypes = [wintypes.HDC, wintypes.HBITMAP, wintypes.UINT, wintypes.UINT, ctypes.c_void_p, ctypes.c_void_p, wintypes.UINT]
            gdi.DeleteObject.argtypes = [wintypes.HGDIOBJ]; gdi.DeleteDC.argtypes = [wintypes.HDC]
            hdc = user32.GetWindowDC(h)
            mem = gdi.CreateCompatibleDC(hdc)
            bmp = gdi.CreateCompatibleBitmap(hdc, w, hh)
            old = gdi.SelectObject(mem, bmp)
            ok = user32.PrintWindow(h, mem, 2)
            class _BMI(ctypes.Structure):
                _fields_ = [('biSize', wintypes.DWORD), ('biWidth', wintypes.LONG), ('biHeight', wintypes.LONG), ('biPlanes', wintypes.WORD), ('biBitCount', wintypes.WORD), ('biCompression', wintypes.DWORD), ('biSizeImage', wintypes.DWORD), ('biXPelsPerMeter', wintypes.LONG), ('biYPelsPerMeter', wintypes.LONG), ('biClrUsed', wintypes.DWORD), ('biClrImportant', wintypes.DWORD)]
            bi = _BMI(); bi.biSize = ctypes.sizeof(_BMI); bi.biWidth = w; bi.biHeight = -hh; bi.biPlanes = 1; bi.biBitCount = 32
            buf = ctypes.create_string_buffer(w * hh * 4)
            lines = gdi.GetDIBits(mem, bmp, 0, hh, buf, ctypes.byref(bi), 0)
            gdi.SelectObject(mem, old); gdi.DeleteObject(bmp); gdi.DeleteDC(mem); user32.ReleaseDC(h, hdc)
            if ok and lines == hh:
                img = Image.frombuffer('RGBA', (w, hh), buf, 'raw', 'BGRA', 0, 1).convert('RGB')
                img.save(path)
                return path
        except Exception:
            pass
    ImageGrab.grab(bbox=(l, t, r, b)).save(path)
    return path

WNDENUMPROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
def _pid_windows(pid):
    found = []
    def cb(h, lparam):
        p = wintypes.DWORD(0)
        user32.GetWindowThreadProcessId(h, ctypes.byref(p))
        if p.value == pid and user32.IsWindowVisible(h):
            found.append(h)
        return True
    try:
        user32.EnumWindows(WNDENUMPROC(cb), 0)
    except Exception:
        pass
    return found

def find_window(timeout=20, pid=None, title='DroidExtend'):
    t0 = time.time()
    while time.time() - t0 < timeout:
        h = user32.FindWindowW(None, title)
        if h:
            return h
        if pid is not None:
            for hh in _pid_windows(pid):
                r = rect(hh)
                if (r[2] - r[0]) > 400 and (r[3] - r[1]) > 300:
                    return hh
        time.sleep(0.15)
    return 0

def list_stage_processes():
    """Return processes named DroidExtend.exe whose path is under STAGE_DIR."""
    rc, out, err = run_cmd(['powershell', '-NoProfile', '-Command',
        "Get-CimInstance Win32_Process -Filter \"Name='DroidExtend.exe'\" | Select-Object ProcessId,ExecutablePath,CommandLine | ConvertTo-Json -Compress"], timeout=20)
    res = []
    if rc == 0 and out.strip():
        try:
            data = json.loads(out.strip())
            if isinstance(data, dict):
                data = [data]
            for d in data:
                ep = (d.get('ExecutablePath') or '')
                if ep and os.path.normcase(ep).startswith(os.path.normcase(STAGE_DIR)):
                    res.append({'pid': int(d.get('ProcessId')), 'path': ep, 'cmd': d.get('CommandLine')})
            return res
        except Exception:
            pass
    return res

def kill_stage_processes(log=print):
    procs = list_stage_processes()
    for p in procs:
        log('killing stale staged process pid=%s' % p['pid'])
        run_cmd(['taskkill', '/F', '/PID', str(p['pid']), '/T'], timeout=15)
    if procs:
        time.sleep(0.5)
    return procs

def get_proc_stats(pid):
    """Return dict rss_mb, cpu_seconds (best effort)."""
    out = {'pid': pid, 'rss_mb': None, 'cpu_seconds': None}
    try:
        class PMC(ctypes.Structure):
            _fields_ = [('cb', wintypes.DWORD), ('PageFaultCount', wintypes.DWORD),
                        ('PeakWorkingSetSize', ctypes.c_size_t), ('WorkingSetSize', ctypes.c_size_t),
                        ('QuotaPeakPagedPoolUsage', ctypes.c_size_t), ('QuotaPagedPoolUsage', ctypes.c_size_t),
                        ('QuotaPeakNonPagedPoolUsage', ctypes.c_size_t), ('QuotaNonPagedPoolUsage', ctypes.c_size_t),
                        ('PagefileUsage', ctypes.c_size_t), ('PeakPagefileUsage', ctypes.c_size_t)]
        PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
        PROCESS_VM_READ = 0x0010
        k32 = ctypes.windll.kernel32; psapi = ctypes.windll.psapi
        handle = k32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, False, int(pid))
        if handle:
            pmc = PMC(); pmc.cb = ctypes.sizeof(PMC)
            if psapi.GetProcessMemoryInfo(handle, ctypes.byref(pmc), pmc.cb):
                out['rss_mb'] = round(pmc.WorkingSetSize / (1024.0 * 1024.0), 2)
            ft = [wintypes.FILETIME() for _ in range(4)]
            if k32.GetProcessTimes(handle, ctypes.byref(ft[0]), ctypes.byref(ft[1]), ctypes.byref(ft[2]), ctypes.byref(ft[3])):
                def to_sec(f):
                    return ((f.dwHighDateTime << 32) | f.dwLowDateTime) / 1e7
                out['cpu_seconds'] = round(to_sec(ft[2]) + to_sec(ft[3]), 3)
            k32.CloseHandle(handle)
    except Exception as e:
        out['error'] = str(e)
    if out['rss_mb'] is None:
        rc, o, _ = run_cmd(['tasklist', '/FI', 'PID eq %d' % int(pid), '/FO', 'CSV', '/NH'], timeout=10)
        m = re.search(r'"([0-9,]+) K"', o)
        if m:
            out['rss_mb'] = round(int(m.group(1).replace(',', '')) / 1024.0, 2)
    return out

# ---------------- settings / logs ----------------
BASE_SETTINGS = {
    'animations': True, 'auto_extra': '', 'auto_stream': False, 'auto_stream_wait': 60,
    'autostart': False, 'backend': 'auto', 'bitrate_mbps': 40, 'check_prerelease': False,
    'check_updates': False, 'close_action': 'quit', 'custom_res': '', 'delete_installer': True,
    'draw_mouse': True, 'encoder': 'libx264', 'fps': 60, 'height': 1080, 'hz': 60,
    'install_apk': True, 'language': 'zh', 'match_phone': True, 'mode': 'mirror',
    'notify': False, 'notify_apk': False, 'notify_driver': False, 'notify_fail': False,
    'notify_manual': False, 'notify_misc': False, 'notify_stream': False, 'notify_update': False,
    'pointer_default': False, 'pos_x': 0, 'pos_y': 0, 'position': 'right', 'preset': 'p4',
    'privacy_accepted': '1', 'quality': 20, 'rate_control': 'vbr', 'reinstall_apk': False,
    'schema_version': 1, 'theme': 'auto', 'touch': True, 'tray_on_close': True,
    'update_dir': '', 'update_offered': '', 'vdd_off_mode': 'deep', 'width': 1920,
    'window': '1304x941+320+320',
}

def prepare_data_dir(data_dir, overrides=None):
    if os.path.isdir(data_dir):
        shutil.rmtree(data_dir, ignore_errors=True)
    os.makedirs(data_dir, exist_ok=True)
    s = dict(BASE_SETTINGS)
    if overrides:
        s.update(overrides)
    with open(os.path.join(data_dir, 'settings.json'), 'w', encoding='utf-8') as f:
        json.dump(s, f, ensure_ascii=False, indent=2)
    return s

def readlog(data_dir):
    try:
        with open(os.path.join(data_dir, 'DroidExtend.log'), encoding='utf-8', errors='replace') as f:
            return f.read()
    except OSError:
        return ''

def clear_log(data_dir):
    p = os.path.join(data_dir, 'DroidExtend.log')
    if os.path.exists(p):
        try:
            os.remove(p)
        except OSError:
            pass

def launch_gui(data_dir, extra=None, implicit=True):
    env = os.environ.copy()
    env.pop('DROIDEXTEND_HOME', None)
    if implicit:
        args = [STAGE_EXE, '--no-elevate', '--data-dir', data_dir] + list(extra or [])
    else:
        args = [STAGE_EXE, 'gui', '--no-elevate', '--data-dir', data_dir] + list(extra or [])
    return subprocess.Popen(args, env=env, cwd=STAGE_DIR, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

def version_output(exe=None):
    exe = exe or STAGE_EXE
    env = os.environ.copy(); env.pop('DROIDEXTEND_HOME', None)
    rc, out, err = run_cmd([exe, '--version'], timeout=20, cwd=STAGE_DIR, env=env)
    return {'rc': rc, 'stdout': out.strip(), 'stderr': err.strip()}

def wait_log(data_dir, patterns, timeout=30, since=0):
    """Wait until any pattern regex matches log text after offset since; return (matched, text)."""
    t0 = time.time()
    while time.time() - t0 < timeout:
        text = readlog(data_dir)[since:]
        for p in patterns:
            if re.search(p, text):
                return p, text
        time.sleep(0.4)
    return None, readlog(data_dir)[since:]

def wait_process_exit(proc, timeout=15):
    t0 = time.time()
    while time.time() - t0 < timeout:
        if proc.poll() is not None:
            return proc.returncode, round(time.time() - t0, 2)
        time.sleep(0.2)
    return None, round(time.time() - t0, 2)

def graceful_quit(proc, hwnd, data_dir, log=print, timeout=18):
    """Normal WM_CLOSE -> quit path; if ask dialog appears click its Quit button; fallback kill."""
    res = {'wm_close_sent': False, 'dialog_clicked': False, 'forced_kill': False}
    if proc.poll() is not None:
        res['exit_code'] = proc.returncode
        res['already_exited'] = True
        return res
    before = len(readlog(data_dir))
    if hwnd and user32.IsWindow(hwnd):
        user32.PostMessageW(hwnd, 0x0010, 0, 0)
        res['wm_close_sent'] = True
    code, elapsed = wait_process_exit(proc, timeout=6)
    if code is not None:
        res['exit_code'] = code; res['exit_elapsed_s'] = elapsed
        return res
    # possible ask dialog: click quit at relative center offset (stage7 t7z: w//2+182, hh//2+83)
    if hwnd and user32.IsWindow(hwnd):
        try:
            l, t, r, b = rect(hwnd); w = r - l; hh = b - t
            click(hwnd, w // 2 + 182, hh // 2 + 83)
            res['dialog_clicked'] = True
        except Exception:
            pass
    code, elapsed = wait_process_exit(proc, timeout=timeout)
    if code is not None:
        res['exit_code'] = code; res['exit_elapsed_s'] = elapsed
        return res
    for p in list_stage_processes():
        if p['pid'] == proc.pid or True:
            run_cmd(['taskkill', '/F', '/PID', str(p['pid']), '/T'], timeout=15)
    res['forced_kill'] = True
    try:
        code = proc.wait(timeout=8)
    except Exception:
        code = None
    res['exit_code'] = code
    return res

def stop_stream_click(hwnd, data_dir, log=print, timeout=18):
    """Click the Stop button (stage10 layout: right-aligned stop center ~= w-76, y=281)."""
    before = len(readlog(data_dir))
    if hwnd and user32.IsWindow(hwnd):
        l, t, r, b = rect(hwnd); w = r - l
        click(hwnd, w - 76, 281)
    pats = [r'已停流', r'会话已停止', r'已停止', r'触摸通道已停止', r'触摸控制已关闭', r'停止投屏', r'stream stopped']
    pat, text = wait_log(data_dir, pats, timeout=timeout, since=before)
    ok = pat is not None
    log('stop click -> stopped=%s pattern=%s' % (ok, pat))
    return ok, text[-1200:]

def archive_text(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w', encoding='utf-8') as f:
        f.write(text)

# regexes for host stats lines
RE_HOST_STATS = re.compile(r'采集\s+(\d+)\s+fps\s+·\s+发送\s+([\d.]+)\s+Mbps(?:\s+·\s+手机\s+收\s+(\d+)\s+fps\s+/\s+显示\s+(\d+)\s+fps\s+·\s+(\d+)\s+ms)?')
RE_PERF = re.compile(r'perf fps=([\d.]+)\s+mbps=([\d.]+)(?:\s+latency_p50_ms=([\d.]+)\s+latency_p90_ms=([\d.]+)\s+latency_max_ms=([\d.]+))?')

def parse_host_stats(text):
    out = []
    for m in RE_HOST_STATS.finditer(text):
        out.append({'fps': int(m.group(1)), 'mbps': float(m.group(2)),
                    'phone_fps': int(m.group(3)) if m.group(3) else None,
                    'phone_display_fps': int(m.group(4)) if m.group(4) else None,
                    'latency_ms': int(m.group(5)) if m.group(5) else None,
                    'line': m.group(0)})
    return out

def parse_perf_lines(lines):
    out = []
    for l in lines:
        m = RE_PERF.search(l)
        if m:
            out.append({'fps': float(m.group(1)), 'mbps': float(m.group(2)),
                        'p50': float(m.group(3)) if m.group(3) else None,
                        'p90': float(m.group(4)) if m.group(4) else None,
                        'max': float(m.group(5)) if m.group(5) else None, 'line': l})
    return out
