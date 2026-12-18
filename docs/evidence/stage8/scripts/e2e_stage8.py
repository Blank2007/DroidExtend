# -*- coding: utf-8 -*-
"""Stage 6 touch real-device E2E runner (tkinter event window + adb input).

Two roles in one file:
  * ``--window`` (internal child process): opens a borderless, topmost tkinter
    window at a known rect on the primary display and logs every
    Motion / ButtonPress / ButtonRelease / MouseWheel event as JSONL with wall
    and monotonic timestamps; prints one ``READY {json}`` line with the actual
    window rect; stays out of the way of other windows (caller picks --rect).
  * runner (default): wakes the phone, sets adb reverse for 27183/27184,
    starts ``dx-app session run ... --touch on --touch-rect ...``, drives
    single-finger touches with ``adb shell input tap/swipe`` (tap, double tap,
    drag, long press -> right click), collects session stdout/summary/trace,
    record jsonl and the tkinter event log into
    ``tools/tmp/stage6-touch/evidence/<run>/``, then cleans up every process
    and adb reverse entry.

Multi-finger gestures (two-finger scroll/tap) cannot be produced through
``adb shell input``; they are exercised over loopback against
``dx-app input serve --inject record`` (with an old-Python reference
comparison) and marked UNVERIFIED on the real device.

Real-device actions require ``--confirm-device`` (only run when the phone and
desktop are free).  ``--loopback-only`` runs just the loopback multi-finger
part and needs no device.

Usage:
  python tools/tmp/stage6-touch/e2e_touch.py --confirm-device --inject win32
  python tools/tmp/stage6-touch/e2e_touch.py --loopback-only --run loopback
"""
from __future__ import annotations

import argparse
import ctypes
from ctypes import wintypes
import hashlib
import json
import math
import os
import re
import shutil
import socket
import subprocess
import sys
import threading
import time

SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(os.path.dirname(SCRIPT_DIR)))
if SCRIPT_DIR not in sys.path:
    sys.path.insert(0, SCRIPT_DIR)
import old_reference as old  # noqa: E402  (same directory)

CREATE_NO_WINDOW = 0x08000000 if os.name == 'nt' else 0
LISTEN_RE = re.compile(r'触摸通道监听 127[.]0[.]0[.]1:([0-9]+)')
FLAG_MOVE, FLAG_LEFTDOWN, FLAG_LEFTUP = 0x0001, 0x0002, 0x0004
FLAG_RIGHTDOWN, FLAG_RIGHTUP = 0x0008, 0x0010
FLAG_WHEEL, FLAG_HWHEEL = 0x0800, 0x1000
FLAG_ABS_MOVE = 0xC001

DEFAULT_GESTURES = 'tap,double-tap,drag,long-press'

GESTURE_SPECS = {
    'tap': {'kind': 'tap', 'nx': 0.5, 'ny': 0.5},
    'double-tap': {'kind': 'double', 'nx': 0.35, 'ny': 0.4},
    'drag': {'kind': 'drag', 'nx': 0.25, 'ny': 0.3, 'nx2': 0.75, 'ny2': 0.7,
             'duration_ms': 600},
    'long-press': {'kind': 'long_press', 'nx': 0.65, 'ny': 0.6, 'hold_ms': 1200},
}


def parse_rect(text):
    parts = [p.strip() for p in str(text).split(',')]
    if len(parts) != 4:
        raise SystemExit('bad --rect %r: expected X,Y,W,H' % (text,))
    x, y, w, h = (int(p) for p in parts)
    if w <= 0 or h <= 0:
        raise SystemExit('bad --rect %r: W,H must be positive' % (text,))
    return (x, y, w, h)


def rect_arg(rect):
    return '%d,%d,%d,%d' % tuple(rect)

def rect_obj(rect):
    return {'left': rect[0], 'top': rect[1], 'width': rect[2], 'height': rect[3]}


def now_wall():
    return round(time.time(), 6)


def expected_screen(rect, nx, ny):
    x = rect[0] + nx * max(rect[2] - 1, 1)
    y = rect[1] + ny * max(rect[3] - 1, 1)
    return (x, y)


def java_round_pos(v):
    """Java Math.round(double) for positive values (floor(v + 0.5))."""
    return int(math.floor(float(v) + 0.5))


def app_view_geometry(disp_w, disp_h, stream_aspect):
    """Mirror MainActivity.VideoSurface.onMeasure (fill=true) + FrameLayout centering.

    The phone (Android MainActivity) displays the stream in 'cover' mode: the
    SurfaceView is laid out at the stream aspect ratio, filling the display and
    overflowing the long edge (cropped, centered).  Touch events arrive in view
    coordinates, so MainActivity normalises by the *view* size, not the screen
    size: nx = (tap_x - view_left) / view_width.
    """
    w, h = int(disp_w), int(disp_h)
    if w > 0 and h > 0 and stream_aspect > 0:
        if w / float(h) > stream_aspect:
            h = java_round_pos(w / stream_aspect)
        else:
            w = java_round_pos(h * stream_aspect)
    left = int(math.trunc((disp_w - w) / 2.0))
    top = int(math.trunc((disp_h - h) / 2.0))
    return {'display_width': int(disp_w), 'display_height': int(disp_h),
            'view_width': w, 'view_height': h, 'left': left, 'top': top,
            'stream_aspect': stream_aspect}


def device_tap_to_u16(tap_x, tap_y, geom):
    """Android MainActivity nx/ny + InputClient.clamp() -> wire u16 (0..65535)."""
    nx = float(tap_x - geom['left']) / max(geom['view_width'], 1)
    ny = float(tap_y - geom['top']) / max(geom['view_height'], 1)
    ix = max(0, min(65535, java_round_pos(max(0.0, min(1.0, nx)) * 65535.0)))
    iy = max(0, min(65535, java_round_pos(max(0.0, min(1.0, ny)) * 65535.0)))
    return ix, iy


def expected_for_spec(rect_dict, desk_dict, geom, dev_size, nx, ny):
    """Spec fraction -> device tap pixel -> Android view normalisation -> host coords."""
    tx = max(0, min(dev_size[0] - 1, java_round_pos(float(nx) * dev_size[0])))
    ty = max(0, min(dev_size[1] - 1, java_round_pos(float(ny) * dev_size[1])))
    res = expected_for_tap_xy(rect_dict, desk_dict, geom, tx, ty)
    res['spec_frac'] = [nx, ny]
    return res


def expected_for_tap_xy(rect_dict, desk_dict, geom, tap_x, tap_y):
    """Device tap pixel -> Android view normalisation -> host screen px + abs tick."""
    ix, iy = device_tap_to_u16(tap_x, tap_y, geom)
    sx, sy = old.old_screen_point(rect_dict, ix, iy)
    mp = old.map_point(desk_dict, rect_dict, ix, iy)
    return {'device_xy': [int(tap_x), int(tap_y)], 'u16': [ix, iy],
            'screen': [sx, sy], 'tick': [mp['dx'], mp['dy']]}


def cursor_pos():
    if os.name != 'nt':
        return None
    try:
        pt = wintypes.POINT()
        if not ctypes.windll.user32.GetCursorPos(ctypes.byref(pt)):
            return None
        return (int(pt.x), int(pt.y))
    except Exception:
        return None


def ensure_dpi_aware():
    """Make this Python process per-monitor DPI aware (physical pixels).

    dx-app (dx-input / dx-display) calls SetProcessDpiAwareness before reading
    screen metrics, so its desktop rect, --touch-rect and injection targets are
    in physical pixels (e.g. 2560x1600).  A plain Python/tkinter process is
    DPI-unaware and sees logical coordinates (2048x1280 at 125% scaling);
    without this call the tkinter window would be placed at logical 300,200
    (physical 375,250) and event x_root values would not match expected_screen.
    Must run before Tk() is created and before GetCursorPos sampling.
    """
    if os.name != 'nt':
        return False
    try:
        if ctypes.windll.shcore.SetProcessDpiAwareness(2) == 0:  # PER_MONITOR_DPI_AWARE
            return True
    except Exception:
        pass
    try:
        return bool(ctypes.windll.user32.SetProcessDPIAware())
    except Exception:
        return False


def ps_quote(s):
    return str(s)


# ---------------------------------------------------------------------------
# tkinter event window (child process)
# ---------------------------------------------------------------------------

def run_window(args):
    ensure_dpi_aware()
    import tkinter as tk
    x, y, w, h = parse_rect(args.rect)
    log_path = args.log
    logf = open(log_path, 'w', encoding='utf-8', buffering=1)

    def emit(kind, ev, **extra):
        rec = {
            't': round(time.time(), 6),
            'm': round(time.monotonic(), 6),
            'event': kind,
            'x': int(getattr(ev, 'x_root', 0)),
            'y': int(getattr(ev, 'y_root', 0)),
            'wx': int(getattr(ev, 'x', 0)),
            'wy': int(getattr(ev, 'y', 0)),
        }
        rec.update(extra)
        try:
            logf.write(json.dumps(rec, ensure_ascii=False) + '\n')
            logf.flush()
        except Exception:
            pass

    root = tk.Tk()
    root.title('stage6-touch-e2e')
    root.overrideredirect(True)
    root.geometry('%dx%d+%d+%d' % (w, h, x, y))
    try:
        root.attributes('-topmost', True)
    except Exception:
        pass
    root.configure(bg='#101820')
    cv = tk.Canvas(root, width=w, height=h, highlightthickness=0, bg='#101820')
    cv.pack(fill='both', expand=True)
    cv.create_text(w // 2, h // 2, text='stage6 touch e2e', fill='#00ff88',
                   font=('Consolas', 28, 'bold'))
    cv.bind('<Motion>', lambda e: emit('motion', e))
    cv.bind('<ButtonPress>', lambda e: emit('press', e, button=int(e.num)))
    cv.bind('<ButtonRelease>', lambda e: emit('release', e, button=int(e.num)))
    cv.bind('<MouseWheel>', lambda e: emit('wheel', e, delta=int(e.delta)))
    cv.bind('<Enter>', lambda e: emit('enter', e))
    cv.bind('<Leave>', lambda e: emit('leave', e))
    root.update_idletasks()
    root.update()
    try:
        root.lift()
        root.focus_force()
    except Exception:
        pass
    root.update()
    info = {
        'requested': rect_obj((x, y, w, h)),
        'actual': {'left': int(root.winfo_rootx()), 'top': int(root.winfo_rooty()),
                   'width': int(root.winfo_width()), 'height': int(root.winfo_height())},
        'screen': {'width': int(root.winfo_screenwidth()),
                   'height': int(root.winfo_screenheight())},
        'hwnd': int(root.winfo_id()),
        'pid': os.getpid(),
    }
    print('READY ' + json.dumps(info, ensure_ascii=False), flush=True)
    root.mainloop()


# ---------------------------------------------------------------------------
# adb / process helpers
# ---------------------------------------------------------------------------

class Adb(object):
    def __init__(self, exe, serial, log_path):
        self.exe = exe
        self.serial = serial or ''
        self.log_path = log_path
        self.lock = threading.Lock()

    def _record(self, entry):
        with self.lock:
            with open(self.log_path, 'a', encoding='utf-8') as f:
                f.write(json.dumps(entry, ensure_ascii=False) + '\n')

    def run(self, *args, timeout=20.0):
        cmd = [self.exe]
        if self.serial:
            cmd += ['-s', self.serial]
        cmd += [str(a) for a in args]
        t0 = time.time()
        try:
            r = subprocess.run(cmd, capture_output=True, text=True, encoding='utf-8',
                               errors='replace', timeout=float(timeout),
                               creationflags=CREATE_NO_WINDOW)
            entry = {'t': round(t0, 6), 'ms': round((time.time() - t0) * 1000.0, 1),
                     'argv': cmd, 'rc': r.returncode,
                     'stdout': (r.stdout or '')[-4000:],
                     'stderr': (r.stderr or '')[-2000:]}
        except Exception as exc:
            entry = {'t': round(t0, 6), 'ms': round((time.time() - t0) * 1000.0, 1),
                     'argv': cmd, 'rc': None, 'error': '%s: %s' % (type(exc).__name__, exc)}
        self._record(entry)
        return entry

    def shell(self, *args, timeout=20.0):
        return self.run('shell', *args, timeout=timeout)

    def shell_script(self, script, timeout=20.0):
        return self.run('shell', script, timeout=timeout)

    def probe(self, *args, timeout=20.0, log_stdout='[full stdout omitted]'):
        """Run adb shell and return the FULL stdout (Adb.run truncates to 4 KB)."""
        cmd = [self.exe]
        if self.serial:
            cmd += ['-s', self.serial]
        cmd += [str(a) for a in args]
        t0 = time.time()
        try:
            r = subprocess.run(cmd, capture_output=True, text=True, encoding='utf-8',
                               errors='replace', timeout=float(timeout),
                               creationflags=CREATE_NO_WINDOW)
            out = r.stdout or ''
            err = r.stderr or ''
            entry = {'t': round(t0, 6), 'ms': round((time.time() - t0) * 1000.0, 1),
                     'argv': cmd, 'rc': r.returncode,
                     'stdout': log_stdout, 'stdout_len': len(out),
                     'stderr': err[-2000:]}
            self._record(entry)
            return {'t': entry['t'], 'ms': entry['ms'], 'argv': cmd,
                    'rc': r.returncode, 'stdout': out, 'stderr': err}
        except Exception as exc:
            entry = {'t': round(t0, 6), 'ms': round((time.time() - t0) * 1000.0, 1),
                     'argv': cmd, 'rc': None,
                     'error': '%s: %s' % (type(exc).__name__, exc)}
            self._record(entry)
            return entry


def device_size_from_adb(adb):
    out = []
    r = adb.shell('wm', 'size')
    out.append(r)
    text = (r.get('stdout') or '') + '\n' + (r.get('stderr') or '')
    size = None
    for line in text.splitlines():
        m = re.search(r'(?:Override|Physical) size:\s*(\d+)x(\d+)', line)
        if m:
            size = (int(m.group(1)), int(m.group(2)))
    if size is None:
        r2 = adb.shell('wm', 'size')
        for line in ((r2.get('stdout') or '') + '\n' + (r2.get('stderr') or '')).splitlines():
            m = re.search(r'(\d+)x(\d+)', line)
            if m:
                size = (int(m.group(1)), int(m.group(2)))
    return size


def display_size_from_adb(adb):
    """Current display size in the active rotation (dumpsys cur=WxH, else wm size).

    wm size reports the natural panel orientation (2136x3200 here) while the
    device may be rotated to landscape (3200x2136); adb shell input tap/swipe
    takes coordinates in the *current* display orientation, and so does the
    Android app's touch view.  dumpsys window displays exposes cur=WxH.
    """
    r = adb.probe('shell', 'dumpsys', 'window', 'displays')
    text = (r.get('stdout') or '') + '\n' + (r.get('stderr') or '')
    m = re.search(r'cur=(\d+)x(\d+)', text)
    if not m:
        m = re.search(r'mDisplayContent=Display\{[^}]*size=(\d+)x(\d+)', text)
    if m:
        w, h = int(m.group(1)), int(m.group(2))
        if w > 0 and h > 0:
            return (w, h), 'dumpsys_window_displays_cur'
    size = device_size_from_adb(adb)
    return size, ('wm_size' if size else None)


def supports_motionevent(adb):
    r = adb.shell('input')
    text = (r.get('stdout') or '') + '\n' + (r.get('stderr') or '')
    return 'motionevent' in text


# ---------------------------------------------------------------------------
# session process (dx-app session run)
# ---------------------------------------------------------------------------

class Proc(object):
    def __init__(self, argv, stdout_path, stderr_path, cwd=None):
        self.argv = argv
        self.stdout_path = stdout_path
        self.stderr_path = stderr_path
        self._out = open(stdout_path, 'wb')
        self._err = open(stderr_path, 'wb')
        self.proc = subprocess.Popen(argv, stdout=self._out, stderr=self._err,
                                     stdin=subprocess.DEVNULL, cwd=cwd,
                                     creationflags=CREATE_NO_WINDOW)
        self.pid = self.proc.pid
        self.started_at = time.time()

    def poll(self):
        return self.proc.poll()

    def wait(self, timeout):
        try:
            return self.proc.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            return None

    def kill(self):
        if self.proc.poll() is None:
            try:
                self.proc.kill()
            except Exception:
                pass
        try:
            self.proc.wait(timeout=5)
        except Exception:
            pass

    def close_files(self):
        for f in (self._out, self._err):
            try:
                f.close()
            except Exception:
                pass

    def stdout_text(self):
        try:
            with open(self.stdout_path, 'r', encoding='utf-8', errors='replace') as f:
                return f.read()
        except Exception:
            return ''

    def stderr_text(self):
        try:
            with open(self.stderr_path, 'r', encoding='utf-8', errors='replace') as f:
                return f.read()
        except Exception:
            return ''


def parse_last_json(text):
    text = (text or '').strip()
    if not text:
        return None
    try:
        whole = json.loads(text)
        if isinstance(whole, dict):
            return whole
    except Exception:
        pass
    for line in reversed(text.splitlines()):
        line = line.strip()
        if not line:
            continue
        try:
            return json.loads(line)
        except Exception:
            continue
    return None


# ---------------------------------------------------------------------------
# loopback multi-finger (two-finger scroll) against `dx-app input serve`
# ---------------------------------------------------------------------------

LOOPBACK_OPS = [
    ('send', [('scroll', 0, 100)]),
    ('wait', 0.05),
    ('send', [('scroll', 0, 100)]),
    ('wait', 0.05),
    ('send', [('scroll', 25, 0), ('scroll', 25, 0)]),
    ('wait', 0.05),
    ('send', [('scroll', 0, -80)]),
    ('wait', 0.05),
    ('send', [('scroll', -45, 45)]),
    ('wait', 0.05),
    ('send', [('rclick', 30000, 30000)]),
    ('wait', 0.05),
    ('send', [('notice', 2)]),
    ('wait', 0.05),
    ('disconnect',),
]


def query_desktop(dx_app):
    r = subprocess.run([dx_app, 'input', 'desktop', '--json'], capture_output=True,
                       text=True, encoding='utf-8', errors='replace', timeout=15,
                       creationflags=CREATE_NO_WINDOW)
    if r.returncode != 0:
        return None, {'rc': r.returncode, 'stdout': r.stdout, 'stderr': r.stderr}
    try:
        data = json.loads(r.stdout)
    except Exception as exc:
        return None, {'rc': r.returncode, 'stdout': r.stdout, 'error': str(exc)}
    phys = data.get('physical')
    desk = None
    if isinstance(phys, dict) and all(k in phys for k in ('left', 'top', 'width', 'height')):
        desk = (int(phys['left']), int(phys['top']), int(phys['width']), int(phys['height']))
    else:
        virt = data.get('virtual')
        if isinstance(virt, dict) and all(k in virt for k in ('left', 'top', 'width', 'height')):
            desk = (int(virt['left']), int(virt['top']), int(virt['width']), int(virt['height']))
    return desk, data


def run_loopback(dx_app, desktop, rect, out_dir, duration=2.6):
    """Drive two-finger scroll batches over loopback to `input serve --inject record`."""
    os.makedirs(out_dir, exist_ok=True)
    record_path = os.path.join(out_dir, 'loopback_record.jsonl')
    stdout_path = os.path.join(out_dir, 'loopback_stdout.txt')
    stderr_path = os.path.join(out_dir, 'loopback_stderr.txt')
    desk_arg = '%d,%d,%d,%d' % tuple(desktop)
    argv = [dx_app, 'input', 'serve', '--port', '0', '--auth', 'off',
            '--inject', 'record', '--record', record_path,
            '--desktop', desk_arg, '--rect', rect_arg(rect),
            '--double-click-ms', '500', '--stuck-after', '0.2',
            '--watchdog-ms', '60000', '--duration', str(duration), '--json']
    proc = Proc(argv, stdout_path, stderr_path, cwd=REPO)
    port = None
    deadline = time.time() + 8.0
    while time.time() < deadline:
        m = LISTEN_RE.search(proc.stderr_text())
        if m:
            port = int(m.group(1))
            break
        if proc.poll() is not None:
            break
        time.sleep(0.05)
    result = {'ok': False, 'argv': argv, 'port': port}
    if port is None:
        result['error'] = 'no listen line; rc=%r stderr=%r' % (proc.poll(), proc.stderr_text()[-500:])
        proc.kill()
        proc.close_files()
        return result
    # oracle from the old Python harness with the same script
    desk_dict = {'left': desktop[0], 'top': desktop[1], 'width': desktop[2], 'height': desktop[3]}
    oracle = old.run_script(LOOPBACK_OPS, desk_dict, rect_obj(rect), double_click_ms=500, stuck_after=0.2)
    import struct as _struct
    rec_struct = _struct.Struct('<BHHI')
    send_errors = []
    try:
        sock = socket.create_connection(('127.0.0.1', port), timeout=3.0)
        sock.settimeout(1.0)
        for op in LOOPBACK_OPS:
            if op[0] == 'send':
                blob = b''.join(rec_struct.pack(*old.normalize_record(r)) for r in op[1])
                sock.sendall(blob)
                time.sleep(0.12)
            elif op[0] == 'wait':
                time.sleep(float(op[1]))
            elif op[0] == 'disconnect':
                try:
                    sock.shutdown(socket.SHUT_RDWR)
                except Exception:
                    pass
                sock.close()
        time.sleep(0.2)
    except Exception as exc:
        send_errors.append('%s: %s' % (type(exc).__name__, exc))
    rc = proc.wait(timeout=max(3.0, duration + 4.0))
    if rc is None:
        proc.kill()
    proc.close_files()
    summary = parse_last_json(proc.stdout_text())
    got = []
    if os.path.isfile(record_path):
        with open(record_path, 'r', encoding='utf-8', errors='replace') as f:
            for line in f:
                line = line.strip()
                if not line:
                    continue
                try:
                    got.append(json.loads(line))
                except Exception:
                    pass
    want = oracle.get('records', [])
    diffs = []
    if len(got) != len(want):
        diffs.append('record count got=%d want=%d' % (len(got), len(want)))
    for i, (g, w) in enumerate(zip(got, want)):
        g = {'flags': int(g.get('flags', 0)), 'dx': int(g.get('dx', 0)),
             'dy': int(g.get('dy', 0)), 'data': int(g.get('data', 0))}
        if g['flags'] != w['flags']:
            diffs.append('rec[%d] flags got=0x%04X want=0x%04X' % (i, g['flags'], w['flags']))
        move = (g['flags'] & 0x8001) == 0x8001
        tol = 1 if move else 0
        if abs(g['dx'] - w['dx']) > tol:
            diffs.append('rec[%d] dx got=%d want=%d' % (i, g['dx'], w['dx']))
        if abs(g['dy'] - w['dy']) > tol:
            diffs.append('rec[%d] dy got=%d want=%d' % (i, g['dy'], w['dy']))
        if g['data'] != w['data']:
            diffs.append('rec[%d] data got=%d want=%d' % (i, g['data'], w['data']))
    stats = (summary or {}).get('stats') if isinstance(summary, dict) else None
    checks = []
    checks.append({'name': 'loopback_rc0', 'ok': rc == 0, 'detail': 'rc=%r' % (rc,)})
    checks.append({'name': 'loopback_summary_ok',
                   'ok': isinstance(summary, dict) and summary.get('ok') is True,
                   'detail': 'keys=%r' % (sorted(summary) if isinstance(summary, dict) else summary,)})
    checks.append({'name': 'loopback_records_match_old', 'ok': not diffs,
                   'detail': 'got=%d want=%d diffs=%r' % (len(got), len(want), diffs[:8])})
    if isinstance(stats, dict):
        ws = oracle.get('stats_normalized', {})
        for key in ('events', 'received', 'merged', 'double_clicks', 'notices'):
            if key in stats and key in ws:
                checks.append({'name': 'loopback_stats_' + key,
                               'ok': int(stats[key]) == int(ws[key]),
                               'detail': 'got=%r want=%r' % (stats[key], ws[key])})
    result.update({'ok': all(c['ok'] for c in checks), 'rc': rc, 'summary': summary,
                   'record_count': len(got), 'oracle_count': len(want),
                   'diffs': diffs[:20], 'checks': checks, 'send_errors': send_errors,
                   'oracle_records': want, 'got_records': got,
                   'multi_finger_real_device': 'UNVERIFIED (adb shell input has no multi-touch)'})
    result.update(script_info())
    with open(os.path.join(out_dir, 'loopback_report.json'), 'w', encoding='utf-8') as f:
        json.dump(result, f, ensure_ascii=False, indent=2)
    return result


# ---------------------------------------------------------------------------
# real-device runner
# ---------------------------------------------------------------------------

def run_gesture(adb, spec, dev_size, use_motionevent, log):
    dev_w, dev_h = dev_size
    nx, ny = float(spec['nx']), float(spec['ny'])
    dx = max(0, min(dev_w - 1, java_round_pos(nx * dev_w)))
    dy = max(0, min(dev_h - 1, java_round_pos(ny * dev_h)))
    entry = {'name': spec['name'], 'kind': spec['kind'], 'nx': nx, 'ny': ny,
             'device_xy': [dx, dy]}
    r = None
    if spec['kind'] == 'tap':
        r = adb.shell('input', 'tap', str(dx), str(dy))
    elif spec['kind'] == 'double':
        if use_motionevent:
            script = ('input motionevent DOWN %d %d; input motionevent UP %d %d; '
                      'input motionevent DOWN %d %d; input motionevent UP %d %d') % (
                          dx, dy, dx, dy, dx, dy, dx, dy)
            r = adb.shell_script(script)
        else:
            r = adb.shell_script('input tap %d %d; input tap %d %d' % (dx, dy, dx, dy))
    elif spec['kind'] == 'drag':
        nx2, ny2 = float(spec['nx2']), float(spec['ny2'])
        x2 = max(0, min(dev_w - 1, java_round_pos(nx2 * dev_w)))
        y2 = max(0, min(dev_h - 1, java_round_pos(ny2 * dev_h)))
        entry.update({'nx2': nx2, 'ny2': ny2, 'device_xy2': [x2, y2],
                      'duration_ms': int(spec.get('duration_ms', 600))})
        r = adb.shell('input', 'swipe', str(dx), str(dy), str(x2), str(y2),
                      str(int(spec.get('duration_ms', 600))))
    elif spec['kind'] == 'long_press':
        hold = int(spec.get('hold_ms', 1200))
        entry['hold_ms'] = hold
        r = adb.shell('input', 'swipe', str(dx), str(dy), str(dx), str(dy), str(hold))
    else:
        raise ValueError('unknown gesture kind %r' % (spec['kind'],))
    entry['adb_rc'] = r.get('rc') if isinstance(r, dict) else None
    entry['adb_ms'] = r.get('ms') if isinstance(r, dict) else None
    return entry


def read_events(path):
    events = []
    if os.path.isfile(path):
        with open(path, 'r', encoding='utf-8', errors='replace') as f:
            for line in f:
                line = line.strip()
                if not line:
                    continue
                try:
                    events.append(json.loads(line))
                except Exception:
                    pass
    return events


def near(ev, px, py, tol=4):
    return abs(float(ev.get('x', -9999)) - px) <= tol and abs(float(ev.get('y', -9999)) - py) <= tol


def rec_flags(rec):
    try:
        return int(rec.get('flags', 0))
    except Exception:
        return 0


def rec_tick(rec):
    try:
        return (int(rec.get('dx', 0)), int(rec.get('dy', 0)))
    except Exception:
        return (0, 0)


def tick_near(rec, tick, tol=2):
    dx, dy = rec_tick(rec)
    return abs(dx - tick[0]) <= tol and abs(dy - tick[1]) <= tol


def match_click_pattern(records, i, tick, want_right=False, tol=2):
    """MOVE(tick), LEFTDOWN/RIGHTDOWN, MOVE*(tick), LEFTUP/RIGHTUP."""
    n = len(records)
    down = FLAG_RIGHTDOWN if want_right else FLAG_LEFTDOWN
    up = FLAG_RIGHTUP if want_right else FLAG_LEFTUP
    if i >= n or rec_flags(records[i]) != FLAG_ABS_MOVE or not tick_near(records[i], tick, tol):
        return i, 'expected MOVE near %r at #%d, got %r' % (
            tick, i, records[i] if i < n else None)
    i += 1
    if i >= n or rec_flags(records[i]) != down:
        return i, 'expected flags %s at #%d, got %r' % (
            hex(down), i, records[i] if i < n else None)
    i += 1
    while i < n and rec_flags(records[i]) == FLAG_ABS_MOVE:
        if not tick_near(records[i], tick, tol + 1):
            return i, 'MOVE tick %r too far from %r at #%d' % (rec_tick(records[i]), tick, i)
        i += 1
    if i >= n or rec_flags(records[i]) != up:
        return i, 'expected flags %s at #%d, got %r' % (
            hex(up), i, records[i] if i < n else None)
    return i + 1, None


def match_drag_pattern(records, i, start_tick, end_tick, tol=2):
    """MOVE(start), LEFTDOWN, MOVE* inside start..end box, LEFTUP."""
    n = len(records)
    if i >= n or rec_flags(records[i]) != FLAG_ABS_MOVE or not tick_near(records[i], start_tick, tol):
        return i, 'expected MOVE near start %r at #%d, got %r' % (
            start_tick, i, records[i] if i < n else None)
    i += 1
    if i >= n or rec_flags(records[i]) != FLAG_LEFTDOWN:
        return i, 'expected LEFTDOWN at #%d, got %r' % (i, records[i] if i < n else None)
    i += 1
    moves = []
    lo_x, hi_x = sorted((start_tick[0], end_tick[0]))
    lo_y, hi_y = sorted((start_tick[1], end_tick[1]))
    # adb swipe emits one extra sample before the end of the gesture; 24 ticks is
    # ~0.94 px in a 2560-wide window, still visually identical (stage8 tolerance fix).
    margin = 24
    while i < n and rec_flags(records[i]) == FLAG_ABS_MOVE:
        tick = rec_tick(records[i])
        if not (lo_x - margin <= tick[0] <= hi_x + margin and
                lo_y - margin <= tick[1] <= hi_y + margin):
            return i, 'drag MOVE tick %r outside box %r..%r at #%d' % (
                tick, start_tick, end_tick, i)
        moves.append(tick)
        i += 1
    if len(moves) < 2:
        return i, 'expected >=2 drag MOVEs, got %d' % len(moves)
    if not tick_near(records[i - 1], end_tick, tol + 2):
        return i - 1, 'last drag MOVE tick %r not near end %r' % (
            rec_tick(records[i - 1]), end_tick)
    if i >= n or rec_flags(records[i]) != FLAG_LEFTUP:
        return i, 'expected LEFTUP after drag at #%d, got %r' % (i, records[i] if i < n else None)
    return i + 1, None


def match_long_press_pattern(records, i, tick, tol=2):
    """Tap at tick (DOWN..UP) followed by right click at tick (RD/RU)."""
    i2, err = match_click_pattern(records, i, tick, want_right=False, tol=tol)
    if err:
        return i2, 'left part: ' + err
    i3, err = match_click_pattern(records, i2, tick, want_right=True, tol=tol)
    if err:
        return i3, 'right part: ' + err
    return i3, None


def match_gesture_sequence(records, gestures):
    """Walk the record JSONL call-for-call against the scripted gestures."""
    cursor = 0
    errors = []
    matched = []
    for g in gestures:
        tick = g.get('expected_tick')
        if not tick:
            errors.append('%s: no expected_tick' % (g.get('name'),))
            break
        kind = g['kind']
        start = cursor
        if kind == 'tap':
            cursor, err = match_click_pattern(records, cursor, tick)
        elif kind == 'double':
            cursor, err = match_click_pattern(records, cursor, tick)
            if err is None:
                cursor, err = match_click_pattern(records, cursor, tick)
        elif kind == 'drag':
            end_tick = g.get('expected_tick2')
            if not end_tick:
                cursor, err = cursor, 'drag has no expected_tick2'
            else:
                cursor, err = match_drag_pattern(records, cursor, tick, end_tick)
        elif kind == 'long_press':
            cursor, err = match_long_press_pattern(records, cursor, tick)
        else:
            cursor, err = cursor, 'unknown kind %r' % (kind,)
        if err:
            errors.append('%s: %s' % (g.get('name'), err))
            break
        matched.append({'name': g.get('name'), 'records': cursor - start,
                        'tick': tick})
    if not errors and cursor != len(records):
        errors.append('extra records after sequence: %d unconsumed (cursor=%d of %d)' % (
            len(records) - cursor, cursor, len(records)))
    return {'ok': not errors, 'cursor': cursor, 'total': len(records),
            'matched': matched, 'errors': errors}


def analyze_toggle(gestures, summary, record_records):
    """Checks for the --touch-toggle-at run: pre-toggle gestures injected, post not."""
    checks = []
    pre = [g for g in gestures if g.get('phase') == 'before_toggle']
    post = [g for g in gestures if g.get('phase') == 'after_toggle']
    seq = match_gesture_sequence(record_records, pre)
    checks.append({'name': 'toggle_pre_gestures_injected', 'ok': seq['ok'],
                   'detail': 'pre=%d post=%d records=%d error=%s' % (
                       len(pre), len(post), len(record_records),
                       '; '.join(seq['errors']) or '-')})
    checks.append({'name': 'toggle_post_gestures_not_injected', 'ok': bool(post) and seq['ok'],
                   'detail': 'post=%d kinds=%s' % (
                       len(post), ','.join(g['kind'] for g in post))})
    logs = summary.get('logs') or [] if isinstance(summary, dict) else []
    toggle_logs = [l for l in logs if 'touch toggle' in str(l)]
    off_logs = [l for l in logs if ('触摸控制已关闭' in str(l) or '触摸控制已开启' in str(l)
                                   or '触摸控制已打开' in str(l) or '触摸控制已恢复' in str(l))]
    checks.append({'name': 'toggle_log_present', 'ok': bool(toggle_logs or off_logs),
                   'detail': 'toggle_logs=%r control_logs=%r' % (toggle_logs[:3], off_logs[:3])})
    touch = summary.get('touch') if isinstance(summary, dict) else None
    if isinstance(touch, dict):
        checks.append({'name': 'toggle_summary_enabled_true',
                       'ok': touch.get('enabled') is True,
                       'detail': 'touch.enabled=%r' % (touch.get('enabled'),)})
    return checks


def analyze_device(rect, gestures, events, summary, inject, record_records,
                   expect_injection=True, sequence_gestures=None,
                   expect_auth_failure=False):
    checks = []

    def add(name, ok, detail=''):
        checks.append({'name': name, 'ok': bool(ok), 'detail': detail})

    if inject == 'record':
        flags = [int(r.get('flags', 0)) for r in record_records]
        seq_gestures = gestures if sequence_gestures is None else sequence_gestures
        if expect_injection:
            add('record_has_move', FLAG_ABS_MOVE in flags,
                'moves=%d of %d' % (flags.count(FLAG_ABS_MOVE), len(flags)))
            add('record_has_left', FLAG_LEFTDOWN in flags and FLAG_LEFTUP in flags,
                'leftdown=%d leftup=%d' % (flags.count(FLAG_LEFTDOWN), flags.count(FLAG_LEFTUP)))
            if any(g['kind'] == 'long_press' for g in seq_gestures):
                add('record_has_right', FLAG_RIGHTDOWN in flags and FLAG_RIGHTUP in flags,
                    'rightdown=%d rightup=%d' % (flags.count(FLAG_RIGHTDOWN), flags.count(FLAG_RIGHTUP)))
        # Record mode must never touch the real cursor: no button/wheel events, and no
        # motion that lines up with a mapped gesture point during a gesture window.
        # A stray `enter`/motion from the desktop cursor resting inside the freshly
        # mapped window before any gesture starts is not injection (run3 saw one).
        bad_btn = [e for e in events if e.get('event') in ('press', 'release', 'wheel')]
        bad_motion = []
        for e in events:
            if e.get('event') != 'motion':
                continue
            et = float(e.get('t', 0))
            for g in gestures:
                g0 = float(g.get('t_start', 0)) - 0.3
                g1 = float(g.get('t_end', 0)) + 0.6
                if not (g0 <= et <= g1):
                    continue
                pts = [p for p in (g.get('expected_screen'), g.get('expected_screen2')) if p]
                if any(abs(float(e.get('x', 1e9)) - p[0]) <= 10 and abs(float(e.get('y', 1e9)) - p[1]) <= 10
                       for p in pts):
                    bad_motion.append(e)
                    break
        add('record_mode_no_tk_events', not bad_btn and not bad_motion,
            'events=%d press_release_wheel=%d matched_motion=%d kinds=%s' % (
                len(events), len(bad_btn), len(bad_motion),
                ','.join(sorted(set(str(e.get('event')) for e in events)))))
        if expect_injection and seq_gestures:
            seq = match_gesture_sequence(record_records, seq_gestures)
            add('record_matches_gesture_sequence', seq['ok'],
                'matched=%d/%d records=%d%s' % (
                    len(seq['matched']), len(seq_gestures), len(record_records),
                    (' errors=' + '; '.join(seq['errors'])) if seq['errors'] else ''))
    else:
        presses = [e for e in events if e.get('event') == 'press']
        releases = [e for e in events if e.get('event') == 'release']
        motions = [e for e in events if e.get('event') == 'motion']
        add('window_got_events', len(presses) > 0 and len(releases) > 0,
            'press=%d release=%d motion=%d' % (len(presses), len(releases), len(motions)))
        for g in gestures:
            exp = g.get('expected_screen')
            if not exp:
                exp = list(expected_screen(rect, g['nx'], g['ny']))
            px, py = exp[0], exp[1]
            t0 = float(g.get('t_start', 0)) - 0.2
            t1 = float(g.get('t_end', 0)) + 1.5
            gp = [e for e in presses if e.get('t', 0) >= t0 and e.get('t', 0) <= t1 and e.get('button') == 1]
            gr = [e for e in releases if e.get('t', 0) >= t0 and e.get('t', 0) <= t1 and e.get('button') == 1]
            if g['kind'] == 'tap':
                ok = any(near(e, px, py) for e in gp) and any(near(e, px, py) for e in gr)
                add('gesture_tap', ok, 'expected=(%.1f,%.1f) left_press=%r' % (px, py, len(gp)))
            elif g['kind'] == 'double':
                at = [e for e in gp if near(e, px, py)]
                ok = len(at) >= 2
                gap_ms = None
                if len(at) >= 2:
                    gap_ms = round((at[1]['t'] - at[0]['t']) * 1000.0, 1)
                    ok = ok and gap_ms <= 600.0
                add('gesture_double_tap', ok,
                    'expected=(%.1f,%.1f) presses=%d gap_ms=%r' % (px, py, len(at), gap_ms))
            elif g['kind'] == 'drag':
                exp2 = g.get('expected_screen2')
                if not exp2:
                    exp2 = list(expected_screen(rect, g['nx2'], g['ny2']))
                px2, py2 = exp2[0], exp2[1]
                p0 = any(near(e, px, py, 5) for e in gp)
                p1 = any(near(e, px2, py2, 6) for e in gr)
                moved = [e for e in motions if e.get('t', 0) >= t0 and e.get('t', 0) <= t1
                         and min(px, px2) - 5 <= e.get('x', -9999) <= max(px, px2) + 5
                         and min(py, py2) - 5 <= e.get('y', -9999) <= max(py, py2) + 5]
                add('gesture_drag', bool(p0 and p1 and len(moved) >= 2),
                    'start=(%.1f,%.1f) end=(%.1f,%.1f) p0=%r p1=%r moves=%d' % (
                        px, py, px2, py2, p0, p1, len(moved)))
            elif g['kind'] == 'long_press':
                rp = [e for e in presses if e.get('t', 0) >= t0 and e.get('t', 0) <= t1 and e.get('button') == 3]
                rr = [e for e in releases if e.get('t', 0) >= t0 and e.get('t', 0) <= t1 and e.get('button') == 3]
                ok = any(near(e, px, py, 5) for e in rp) and any(near(e, px, py, 5) for e in rr)
                add('gesture_long_press_right_click', ok,
                    'expected=(%.1f,%.1f) right_press=%d right_release=%d left_press=%d' % (
                        px, py, len(rp), len(rr), len(gp)))
    if isinstance(summary, dict):
        add('summary_ok', summary.get('ok') is True, 'ok=%r' % (summary.get('ok'),))
        touch = summary.get('touch')
        add('summary_has_touch_snapshot', isinstance(touch, dict), 'touch=%r' % (touch,))
        if isinstance(touch, dict):
            stats = touch.get('stats') if isinstance(touch.get('stats'), dict) else touch
            ev = stats.get('events') if isinstance(stats, dict) else None
            if expect_injection:
                add('touch_events_nonzero', isinstance(ev, int) and ev > 0, 'events=%r' % (ev,))
            logs = summary.get('logs') or []
            add('touch_connected_log', any('触摸通道已连接' in str(l) for l in logs),
                'connect_lines=%d' % sum(1 for l in logs if '触摸通道已连接' in str(l)))
            if not expect_auth_failure:
                add('no_auth_failure_log', not any('触摸认证失败' in str(l) for l in logs),
                    'failure_lines=%d' % sum(1 for l in logs if '触摸认证失败' in str(l)))
    add('multi_finger_real_device_unverified', True,
        'adb shell input cannot send multi-touch; see loopback_report.json')
    return checks


def analyze_strict(summary, record_records, burst_count, rapid_taps=0):
    """Checks for the strict-auth real-device run (old APK 2.4.9 must be rejected)."""
    checks = []

    def add(name, ok, detail=''):
        checks.append({'name': name, 'ok': bool(ok), 'detail': detail})

    logs = (summary.get('logs') or []) if isinstance(summary, dict) else []
    touch = summary.get('touch') if isinstance(summary, dict) else {}
    touch = touch if isinstance(touch, dict) else {}
    fail_logs = [l for l in logs if '触摸认证失败' in str(l) and '次数过多' not in str(l)]
    add('strict_auth_failure_logged', len(fail_logs) > 0,
        'failure_lines=%d sample=%r' % (len(fail_logs), fail_logs[:2]))
    rejected = int(touch.get('rejected_auth') or 0)
    add('strict_rejected_auth_nonzero', rejected > 0,
        'rejected_auth=%r auth=%r' % (touch.get('rejected_auth'), touch.get('auth')))
    legacy = int(touch.get('legacy_clients') or 0)
    authd = int(touch.get('authenticated_clients') or 0)
    add('strict_no_legacy_or_authenticated', legacy == 0 and authd == 0,
        'legacy_clients=%r authenticated_clients=%r' % (legacy, authd))
    ev = touch.get('events')
    add('strict_no_injection', len(record_records) == 0 and int(ev or 0) == 0,
        'record_lines=%d events=%r' % (len(record_records), ev))
    if burst_count > 0 or rapid_taps > 0:
        rl = [l for l in logs if '触摸认证失败次数过多' in str(l)]
        add('strict_rate_limit_logged', len(rl) > 0,
            'cooldown_lines=%d burst=%d rapid=%d rejected_auth=%r' % (
                len(rl), burst_count, rapid_taps, rejected))
        add('strict_rate_limit_once_per_cooldown', len(rl) <= 1,
            'cooldown_lines=%d' % len(rl))
    return checks


def analyze_auth(summary, record_records, expect, burst_count=0, rapid_taps=0, touch_auth=''):
    """Auth expectations for stage 8: pass / legacy / reject (compat or strict)."""
    checks = []

    def add(name, ok, detail=''):
        checks.append({'name': name, 'ok': bool(ok), 'detail': detail})

    logs = (summary.get('logs') or []) if isinstance(summary, dict) else []
    touch = summary.get('touch') if isinstance(summary, dict) else {}
    touch = touch if isinstance(touch, dict) else {}
    legacy = int(touch.get('legacy_clients') or 0)
    authd = int(touch.get('authenticated_clients') or 0)
    rejected = int(touch.get('rejected_auth') or 0)
    fail_logs = [l for l in logs if '触摸认证失败' in str(l) and '次数过多' not in str(l)]
    ev = touch.get('events')
    connected = [l for l in logs if '触摸通道已连接' in str(l)]
    add('auth_connected_log', len(connected) > 0, 'connect_lines=%d' % len(connected))
    if expect == 'pass':
        add('auth_authenticated', authd >= 1 and rejected == 0,
            'authenticated_clients=%r rejected_auth=%r' % (authd, rejected))
        add('auth_no_legacy_clients', legacy == 0, 'legacy_clients=%r' % (legacy,))
        add('auth_no_failure_log', len(fail_logs) == 0, 'failure_lines=%d' % len(fail_logs))
        add('auth_events_nonzero', isinstance(ev, int) and ev > 0, 'events=%r' % (ev,))
    elif expect == 'legacy':
        add('legacy_client_counted', legacy >= 1, 'legacy_clients=%r' % (legacy,))
        add('legacy_no_authenticated', authd == 0, 'authenticated_clients=%r' % (authd,))
        add('legacy_no_rejected', rejected == 0, 'rejected_auth=%r' % (rejected,))
        add('legacy_no_failure_log', len(fail_logs) == 0, 'failure_lines=%d' % len(fail_logs))
        legacy_logs = [l for l in logs if '旧版手机客户端（未认证）已连接' in str(l)]
        add('legacy_compat_logged', len(legacy_logs) >= 1, 'legacy_lines=%d' % len(legacy_logs))
        add('legacy_events_nonzero', isinstance(ev, int) and ev > 0, 'events=%r' % (ev,))
    elif expect == 'reject':
        add('reject_failure_logged', len(fail_logs) > 0,
            'failure_lines=%d sample=%r' % (len(fail_logs), fail_logs[:2]))
        add('reject_rejected_auth_nonzero', rejected > 0,
            'rejected_auth=%r auth=%r' % (touch.get('rejected_auth'), touch.get('auth')))
        add('reject_no_legacy_or_authenticated', legacy == 0 and authd == 0,
            'legacy_clients=%r authenticated_clients=%r' % (legacy, authd))
        add('reject_no_injection', len(record_records) == 0 and int(ev or 0) == 0,
            'record_lines=%d events=%r' % (len(record_records), ev))
        if burst_count > 0 or rapid_taps > 0:
            rl = [l for l in logs if '触摸认证失败次数过多' in str(l)]
            add('reject_rate_limit_logged', len(rl) > 0,
                'cooldown_lines=%d burst=%d rapid=%d rejected_auth=%r' % (
                    len(rl), burst_count, rapid_taps, rejected))
            add('reject_rate_limit_once_per_cooldown', len(rl) <= 1,
                'cooldown_lines=%d' % len(rl))
    return checks


def analyze_disconnect_hold(summary, record_records):
    """Checks for --hold-force-stop: EOF while held releases LEFTUP + logs."""
    checks = []

    def add(name, ok, detail=''):
        checks.append({'name': name, 'ok': bool(ok), 'detail': detail})

    logs = (summary.get('logs') or []) if isinstance(summary, dict) else []
    touch = summary.get('touch') if isinstance(summary, dict) else {}
    touch = touch if isinstance(touch, dict) else {}
    flags = [rec_flags(r) for r in record_records]
    down_indices = [i for i, f in enumerate(flags) if f == FLAG_LEFTDOWN]
    down_idx = down_indices[-1] if down_indices else -1
    up_indices = [i for i, f in enumerate(flags) if f == FLAG_LEFTUP]
    last_up = up_indices[-1] if up_indices else -1
    add('hold_left_down_recorded', down_idx >= 0,
        'last_leftdown_idx=%d total=%d tail=%s' % (
            down_idx, len(flags), [hex(f) for f in flags[-6:]]))
    add('hold_release_leftup_after_down', last_up > down_idx >= 0,
        'last_leftdown_idx=%d last_leftup_idx=%d total=%d' % (down_idx, last_up, len(flags)))
    add('hold_release_leftup_is_last_record', last_up >= 0 and last_up == len(flags) - 1,
        'last_up=%d total=%d tail=%s' % (
            last_up, len(flags), [hex(f) for f in flags[-4:]]))
    # host EOF release emits LEFTUP right after the held LEFTDOWN with no MOVE in
    # between; the device's own UP would send MOVE(x,y) then LEFTUP.
    host_release_shape = last_up > 0 and flags[last_up - 1] == FLAG_LEFTDOWN
    reset_logs = [l for l in logs if '触摸手势已被重置（手机断开）' in str(l)]
    disc_logs = [l for l in logs if '触摸通道已断开' in str(l)]
    add('hold_disconnect_reset_logged', len(reset_logs) > 0,
        'reset_lines=%d sample=%r' % (len(reset_logs), reset_logs[:1]))
    add('hold_disconnect_logged', len(disc_logs) > 0,
        'disconnect_lines=%d sample=%r' % (len(disc_logs), disc_logs[:1]))
    add('hold_release_was_host_eof_not_device_up', host_release_shape,
        'record_before_leftup=%s (host EOF release emits LEFTUP right after LEFTDOWN; device UP sends MOVE then LEFTUP)' % (
            hex(flags[last_up - 1]) if last_up > 0 else None))
    add('hold_stats_disconnected_at_end', touch.get('active_client') is None,
        'active_client=%r events=%r' % (touch.get('active_client'), touch.get('events')))
    return checks


def _sha256_file(path):
    with open(path, 'rb') as f:
        return hashlib.sha256(f.read()).hexdigest()


def script_info():
    """Self-proof embedded in every report: hash + freeze time of this runner."""
    p = os.path.abspath(__file__)
    st = os.stat(p)
    return {
        'script_path': p,
        'script_sha256': _sha256_file(p),
        'script_bytes': st.st_size,
        'script_frozen_at': time.strftime('%Y-%m-%dT%H:%M:%S', time.localtime(st.st_mtime)),
        'script_mtime': st.st_mtime,
    }


def prepare_dx_app(src_path, inject, allow_temp_copy=True):
    """Resolve the dx-app executable actually launched, copying win32 runs to Temp.

    Environment quirk (measured in this repo on 2026-12-19): processes whose image
    lives inside the workspace (D:/dsh projects/droid-extend) get SendInput()
    silently ignored (returns 1, cursor does not move) and SetCursorPos() returns 0;
    the exact same bytes copied to %LOCALAPPDATA%/Temp inject normally.  The copy
    keeps the SHA256 identical, and the evidence records both paths and hashes.
    """
    info = {'path': src_path}
    try:
        st = os.stat(src_path)
        info.update({'size': st.st_size,
                     'mtime': time.strftime('%Y-%m-%d %H:%M:%S', time.localtime(st.st_mtime)),
                     'sha256': _sha256_file(src_path)})
    except Exception as exc:
        info['error'] = str(exc)
        return src_path, info
    exec_path = src_path
    if inject == 'win32' and allow_temp_copy:
        try:
            base = os.environ.get('LOCALAPPDATA') or os.path.expanduser('~')
            temp_dir = os.path.join(base, 'Temp', 'stage6-touch')
            os.makedirs(temp_dir, exist_ok=True)
            dst = os.path.join(temp_dir, 'dx-app.exe')
            need = True
            if os.path.isfile(dst) and os.path.getsize(dst) == st.st_size:
                try:
                    need = _sha256_file(dst) != info['sha256']
                except Exception:
                    need = True
            if need:
                shutil.copy2(src_path, dst)
            exec_hash = _sha256_file(dst)
            if exec_hash != info['sha256']:
                raise RuntimeError('temp copy hash mismatch: %s != %s' % (exec_hash, info['sha256']))
            exec_path = dst
            info['temp_copy'] = True
            info['exec_path'] = dst
            info['exec_sha256'] = exec_hash
            info['temp_copy_reason'] = 'workspace executables cannot inject input in this environment; identical copy runs from Temp'
        except Exception as exc:
            info['temp_copy_error'] = str(exc)
            exec_path = src_path
    else:
        info['temp_copy'] = False
        info['exec_path'] = src_path
        info['exec_sha256'] = info.get('sha256', '')
    return exec_path, info


def run_real_device(args):
    run = args.run
    out_dir = os.path.join(args.evidence_dir, run)
    os.makedirs(out_dir, exist_ok=True)
    rect = parse_rect(args.rect)
    report = {'run': run, 'started_at': now_wall(), 'rect': rect_obj(rect),
              'inject': args.inject, 'dx_app': args.dx_app, 'adb': args.adb,
              'serial': args.serial, 'gestures': args.gestures, 'checks': [],
              'limitations': ['multi-finger scroll/tap cannot be produced via adb shell input; UNVERIFIED on device (loopback tested)'],
              'paths': {}}
    report.update(script_info())
    exec_dx_app, dx_info = prepare_dx_app(args.dx_app, args.inject, not args.no_temp_copy)
    report['dx_app_info'] = dx_info
    report['dx_app_exec'] = exec_dx_app
    adb_log = os.path.join(out_dir, 'adb_log.jsonl')
    adb = Adb(args.adb, args.serial, adb_log)
    window_proc = None
    session = None
    reverse_ok = []
    gesture_entries = []
    try:
        # ---- desktop geometry (physical union from `input desktop --json`)
        desk, desktop_info = query_desktop(exec_dx_app)
        if desk is None:
            raise RuntimeError('input desktop failed: %r' % (desktop_info,))
        desk_dict = rect_obj(desk)
        report['desktop'] = desk_dict
        with open(os.path.join(out_dir, 'desktop.json'), 'w', encoding='utf-8') as f:
            json.dump(desktop_info, f, ensure_ascii=False, indent=2)
        # ---- device size: explicit --device-size or detected after the app is up
        dev_size = None
        if args.device_size and args.device_size != 'auto':
            parts = [int(p) for p in args.device_size.replace('x', ',').split(',')]
            dev_size = (parts[0], parts[1])
        use_motion = supports_motionevent(adb)
        report['motionevent_supported'] = use_motion

        # ---- wake + unlock + launch
        dev_secret = getattr(args, 'device_secret', '') or ''
        def start_args():
            a = ['am', 'start', '-n', args.component]
            if dev_secret:
                a += ['--es', 'touch_secret', dev_secret]
            return a
        if not args.skip_wake:
            adb.shell('input', 'keyevent', 'KEYCODE_WAKEUP')
            time.sleep(0.3)
            adb.shell('wm', 'dismiss-keyguard')
            time.sleep(0.5)
            if not dev_secret:
                # A keyed launch has to wait until the reverse forward and the
                # touch server exist; otherwise the first handshake races both.
                adb.shell(*start_args())
                time.sleep(1.0)
        # ---- adb reverse for stream + touch ports
        for p in (args.port, args.touch_port):
            r = adb.run('reverse', 'tcp:%d' % p, 'tcp:%d' % p)
            reverse_ok.append((p, r.get('rc') == 0))
        report['adb_reverse'] = reverse_ok

        # ---- tkinter event window
        events_path = os.path.join(out_dir, 'events.jsonl')
        win_stdout = os.path.join(out_dir, 'window_stdout.txt')
        win_stderr = os.path.join(out_dir, 'window_stderr.txt')
        window_proc = Proc([sys.executable, os.path.abspath(__file__), '--window',
                            '--rect', rect_arg(rect), '--log', events_path],
                           win_stdout, win_stderr, cwd=REPO)
        deadline = time.time() + 12.0
        win_info = None
        while time.time() < deadline:
            txt = window_proc.stdout_text()
            m = re.search(r'^READY (.*)$', txt, re.M)
            if m:
                win_info = json.loads(m.group(1))
                break
            if window_proc.poll() is not None:
                break
            time.sleep(0.05)
        report['window'] = win_info
        if win_info is None:
            raise RuntimeError('tkinter window failed to start: %r' % (window_proc.stderr_text()[-500:],))
        report['paths']['events'] = events_path

        # ---- session run
        trace_path = os.path.join(out_dir, 'trace.jsonl')
        record_path = os.path.join(out_dir, 'record.jsonl')
        sess_stdout = os.path.join(out_dir, 'session_stdout.txt')
        sess_stderr = os.path.join(out_dir, 'session_stderr.txt')
        gestures = []
        for name in [n.strip() for n in args.gestures.split(',') if n.strip()]:
            if name not in GESTURE_SPECS:
                raise RuntimeError('unknown gesture %r (known: %s)' % (name, ', '.join(sorted(GESTURE_SPECS))))
            spec = dict(GESTURE_SPECS[name])
            spec['name'] = name
            gestures.append(spec)
        est = args.settle + 1.5
        for g in gestures:
            if g['kind'] == 'drag':
                est += g.get('duration_ms', 600) / 1000.0 + 1.0
            elif g['kind'] == 'long_press':
                est += g.get('hold_ms', 1200) / 1000.0 + 1.2
            else:
                est += 1.2
        toggle_at = float(getattr(args, 'touch_toggle_at', 0.0) or 0.0)
        burst_count = int(getattr(args, 'tap_burst', 0) or 0)
        tap_gap = float(getattr(args, 'tap_gap', 0.85) or 0.85)
        hold_force_stop = bool(getattr(args, 'hold_force_stop', False))
        rapid_taps = int(getattr(args, 'rapid_taps', 0) or 0)
        rapid_gap_ms = float(getattr(args, 'rapid_gap_ms', 60.0) or 60.0)
        if toggle_at > 0:
            # first gesture before the toggle, remaining ones after it
            est = max(est, toggle_at + 2.5 + 2.0 * max(0, len(gestures) - 1))
        if burst_count > 0:
            est += burst_count * (tap_gap + 0.4) + 2.0
        if hold_force_stop:
            # default gesture loop, then hold swipe -> force-stop -> joins and settle
            est = max(est, float(args.settle) + 5.0 + 4.0 * 2.5 +
                      float(getattr(args, 'force_stop_after', 1.2) or 1.2) +
                      float(getattr(args, 'hold_ms', 3000) or 3000) / 1000.0 + 4.0)
        if rapid_taps > 0:
            # rapid taps (strict auth rate-limit) plus 12 s so the session outlives the
            # 10 s cooldown and the post-cooldown rejects are captured in the summary.
            est = max(est, float(args.settle) + 3.0 + 4.0 * 2.5) + \
                rapid_taps * ((rapid_gap_ms + 80.0) / 1000.0) + 12.0
        smoke_lifecycle = bool(getattr(args, 'smoke_lifecycle', False))
        if smoke_lifecycle:
            # initial taps + home/relaunch + screen off/on/relaunch (each with settle)
            est = max(est, float(args.settle) + 3.0 + 4.0 * 2.5) + 3 * 2.2 + 12.0
        duration = max(float(args.duration), est + 4.0) if args.duration > 0 else est + 4.0
        if dev_secret:
            # the keyed app launch happens after the session is already up
            duration += 4.0
        report['session_duration_s'] = round(duration, 2)
        argv = [exec_dx_app, 'session', 'run', '--capture', args.capture,
                '--width', str(args.width), '--height', str(args.height),
                '--fps', str(args.fps), '--bitrate', str(args.bitrate),
                '--quality', str(args.quality), '--gop', str(args.gop),
                '--port', str(args.port), '--touch', 'on',
                '--touch-port', str(args.touch_port),
                '--touch-rect', rect_arg(rect),
                '--trace', trace_path, '--duration', ('%.2f' % duration),
                '--json', '--quiet', '--no-log',
                '--ensure-reverse']
        if not dev_secret:
            # dx-app --launch force-stops and starts the app without any intent
            # extras, which would drop --es touch_secret; keyed runs launch the
            # app themselves once the touch server is listening.
            argv += ['--launch', '--component', args.component]
        if args.inject and args.inject != 'win32':
            argv += ['--touch-inject', args.inject]
        if args.inject == 'record':
            argv += ['--touch-record', record_path]
        if toggle_at > 0:
            argv += ['--touch-toggle-at', '%.3f' % toggle_at]
        if getattr(args, 'touch_auth', ''):
            argv += ['--touch-auth', args.touch_auth]
        if getattr(args, 'touch_secret', ''):
            argv += ['--touch-secret', args.touch_secret]
        if args.serial:
            argv += ['--serial', args.serial]
        if args.adb:
            argv += ['--adb', args.adb]
        if args.root:
            argv += ['--root', args.root]
        report['session_argv'] = argv
        session = Proc(argv, sess_stdout, sess_stderr, cwd=REPO)
        # wait for capture trace to appear, then settle while app + input connect
        deadline = time.time() + min(20.0, float(args.start_timeout))
        while time.time() < deadline:
            if os.path.isfile(trace_path) and os.path.getsize(trace_path) > 0:
                break
            if session.poll() is not None:
                break
            time.sleep(0.1)
        time.sleep(max(0.0, float(args.settle)))
        if session.poll() is not None:
            raise RuntimeError('session exited early rc=%r: %r' % (
                session.poll(), session.stderr_text()[-800:]))
        if dev_secret:
            adb.shell('am', 'force-stop', args.component.split('/')[0])
            time.sleep(0.4)
            adb.shell(*start_args())
            time.sleep(2.2)
        if dev_size is None:
            dev_size, dev_size_source = display_size_from_adb(adb)
            if dev_size is None:
                raise RuntimeError('could not determine device display size')
        else:
            dev_size_source = 'option'
        report['device_size'] = list(dev_size)
        report['device_size_source'] = dev_size_source
        stream_aspect = float(args.width) / float(args.height)
        geom = app_view_geometry(dev_size[0], dev_size[1], stream_aspect)
        report['view_geometry'] = geom
        cursor_before = cursor_pos()
        toggle_wall = (session.started_at + toggle_at) if toggle_at > 0 else None
        if toggle_wall is not None and time.time() > toggle_wall - 1.0:
            report['toggle_warning'] = 'first gesture starts too close to toggle_at=%.2f' % toggle_at
        burst_entries = []

        def _expected_entry(g, entry):
            exp = expected_for_tap_xy(rect_obj(rect), desk_dict, geom,
                                      entry['device_xy'][0], entry['device_xy'][1])
            entry['expected_screen'] = exp['screen']
            entry['expected_tick'] = exp['tick']
            entry['expected_u16'] = exp['u16']
            if g['kind'] == 'drag':
                exp2 = expected_for_tap_xy(rect_obj(rect), desk_dict, geom,
                                           entry['device_xy2'][0], entry['device_xy2'][1])
                entry['expected_screen2'] = exp2['screen']
                entry['expected_tick2'] = exp2['tick']
                entry['expected_u162'] = exp2['u16']
            return entry

        # ---- gestures
        for idx, g in enumerate(gestures):
            if toggle_wall is not None and idx > 0:
                target = toggle_wall + 2.5
                if time.time() < target:
                    time.sleep(target - time.time())
            t_start = now_wall()
            entry = run_gesture(adb, g, dev_size, use_motion, adb_log)
            t_end = now_wall()
            entry['t_start'] = t_start
            entry['t_end'] = t_end
            if toggle_wall is not None:
                entry['phase'] = 'before_toggle' if t_start < toggle_wall else 'after_toggle'
            _expected_entry(g, entry)
            gesture_entries.append(entry)
            wait = 1.0
            if g['kind'] == 'drag':
                wait = g.get('duration_ms', 600) / 1000.0 + 0.8
            elif g['kind'] == 'long_press':
                wait = g.get('hold_ms', 1200) / 1000.0 + 1.0
            elif g['kind'] == 'double':
                wait = 1.4
            time.sleep(wait)
        # ---- tap burst (strict auth / rate limit)
        if burst_count > 0:
            spec = dict(GESTURE_SPECS['tap'])
            spec['name'] = 'burst-tap'
            for bi in range(burst_count):
                t_start = now_wall()
                entry = run_gesture(adb, spec, dev_size, use_motion, adb_log)
                t_end = now_wall()
                entry['t_start'] = t_start
                entry['t_end'] = t_end
                entry['burst_index'] = bi
                _expected_entry(spec, entry)
                burst_entries.append(entry)
                time.sleep(tap_gap)
            report['burst_gestures'] = burst_entries
        # ---- lifecycle smoke: background (HOME) -> relaunch, lock (SLEEP) -> wake -> relaunch
        lifecycle_entries = []
        if smoke_lifecycle:
            def _life_tap(name, phase):
                sp = dict(GESTURE_SPECS['tap'])
                sp['name'] = name
                ts = now_wall()
                en = run_gesture(adb, sp, dev_size, use_motion, adb_log)
                te = now_wall()
                en['t_start'] = ts
                en['t_end'] = te
                en['phase'] = phase
                _expected_entry(sp, en)
                gesture_entries.append(en)
                lifecycle_entries.append(en)
                time.sleep(1.0)
            pkg = args.component.split('/')[0]
            adb.shell('input', 'keyevent', 'KEYCODE_HOME')
            time.sleep(1.6)
            adb.shell(*start_args())
            time.sleep(2.2)
            _life_tap('lifecycle-after-home', 'after_home')
            adb.shell('input', 'keyevent', 'KEYCODE_SLEEP')
            time.sleep(1.6)
            adb.shell('input', 'keyevent', 'KEYCODE_WAKEUP')
            time.sleep(0.4)
            adb.shell('wm', 'dismiss-keyguard')
            time.sleep(0.5)
            adb.shell(*start_args())
            time.sleep(2.0)
            _life_tap('lifecycle-after-sleep', 'after_sleep')
            report['lifecycle'] = {'gestures': lifecycle_entries}
        # ---- rapid tap burst in ONE on-device shell script (strict auth rate limit)
        if rapid_taps > 0:
            tx = max(0, min(dev_size[0] - 1, java_round_pos(0.5 * dev_size[0])))
            ty = max(0, min(dev_size[1] - 1, java_round_pos(0.5 * dev_size[1])))
            gap_s = max(0.0, rapid_gap_ms / 1000.0)
            parts = []
            for i in range(rapid_taps):
                if i > 0 and gap_s > 0:
                    parts.append('sleep %.3f' % gap_s)
                parts.append('input tap %d %d' % (tx, ty))
            script = '; '.join(parts)
            t_start = now_wall()
            rr = adb.shell_script(script, timeout=rapid_taps * (gap_s + 0.6) + 15.0)
            t_end = now_wall()
            report['rapid_taps'] = {
                'count': rapid_taps, 'gap_ms': rapid_gap_ms,
                'device_xy': [tx, ty], 't_start': t_start, 't_end': t_end,
                'adb_ms': rr.get('ms'), 'adb_rc': rr.get('rc'), 'script_len': len(script)}
        # ---- hold press then force-stop the app (disconnect while held)
        if hold_force_stop:
            tx = max(0, min(dev_size[0] - 1, java_round_pos(0.5 * dev_size[0])))
            ty = max(0, min(dev_size[1] - 1, java_round_pos(0.5 * dev_size[1])))
            hold_ms = int(getattr(args, 'hold_ms', 3000) or 3000)
            fs_after = float(getattr(args, 'force_stop_after', 1.2) or 1.2)
            t_hold = now_wall()
            hold_info = {'device_xy': [tx, ty], 't_hold_start': t_hold,
                         'hold_ms': hold_ms}
            report['hold_force_stop'] = hold_info
            if use_motion:
                # `input motionevent DOWN` leaves the press held (no UP).  The old APK
                # turns a 500 ms hold into UP+RCLICK on its own, so force-stop as soon as
                # the host record file shows the LEFTDOWN instead of sleeping a fixed delay.
                base_records = 0
                if os.path.isfile(record_path):
                    with open(record_path, 'r', encoding='utf-8', errors='replace') as f:
                        base_records = sum(1 for ln in f if ln.strip())
                hold_info['method'] = 'motionevent_down'
                rd = adb.shell('input', 'motionevent', 'DOWN', str(tx), str(ty), timeout=10.0)
                hold_info['down'] = {'rc': rd.get('rc'), 'ms': rd.get('ms')}
                t_down = now_wall()
                hold_info['t_down_done'] = t_down
                seen = False
                deadline = time.time() + 2.0
                while time.time() < deadline:
                    if os.path.isfile(record_path):
                        try:
                            with open(record_path, 'r', encoding='utf-8', errors='replace') as f:
                                lines = [ln for ln in f if ln.strip()]
                            if len(lines) > base_records:
                                new_recs = [json.loads(ln) for ln in lines[base_records:]]
                                if any(int(r0.get('flags', 0)) == FLAG_LEFTDOWN for r0 in new_recs):
                                    seen = True
                                    break
                        except Exception:
                            pass
                    time.sleep(0.01)
                hold_info['down_seen_in_record'] = seen
                t_fs = now_wall()
                fs = adb.shell('am', 'force-stop', args.component.split('/')[0])
                hold_info.update({'t_force_stop': t_fs, 'force_stop_rc': fs.get('rc'),
                                  'force_stop_latency_ms': round((now_wall() - t_fs) * 1000.0, 1)})
                time.sleep(2.5)
            else:
                # fallback: hold with a stationary swipe in the background and force-stop
                # before the 500 ms long-press threshold would turn it into UP+RCLICK.
                hold_res = {}

                def _hold_swipe():
                    hold_res['r'] = adb.shell('input', 'swipe', str(tx), str(ty),
                                              str(tx), str(ty), str(hold_ms),
                                              timeout=hold_ms / 1000.0 + 15.0)

                th = threading.Thread(target=_hold_swipe, daemon=True)
                th.start()
                time.sleep(min(fs_after, 0.25))
                t_fs = now_wall()
                fs = adb.shell('am', 'force-stop', args.component.split('/')[0])
                hold_info.update({'method': 'swipe_thread', 't_force_stop': t_fs,
                                  'force_stop_rc': fs.get('rc')})
                th.join(timeout=hold_ms / 1000.0 + 3.0)
                hold_info['hold'] = hold_res.get('r')
                time.sleep(2.5)
        time.sleep(0.8)
        cursor_after = cursor_pos()
        report['gestures'] = gesture_entries
        report['cursor'] = {'before': cursor_before, 'after': cursor_after}
        # ---- wait for session to end
        rc = session.wait(timeout=duration + 20.0)
        if rc is None:
            session.kill()
            rc = session.proc.returncode
        session.close_files()
        report['session_rc'] = rc
        summary = parse_last_json(session.stdout_text())
        report['summary'] = summary
        report['paths'].update({'session_stdout': sess_stdout, 'session_stderr': sess_stderr,
                                'trace': trace_path, 'summary': os.path.join(out_dir, 'session_summary.json')})
        if isinstance(summary, dict):
            with open(os.path.join(out_dir, 'session_summary.json'), 'w', encoding='utf-8') as f:
                json.dump(summary, f, ensure_ascii=False, indent=2)
        events = read_events(events_path)
        record_records = []
        if os.path.isfile(record_path):
            with open(record_path, 'r', encoding='utf-8', errors='replace') as f:
                for line in f:
                    line = line.strip()
                    if line:
                        try:
                            record_records.append(json.loads(line))
                        except Exception:
                            pass
            report['paths']['record'] = record_path
        report['record_count'] = len(record_records)
        report['event_count'] = len(events)
        is_strict = getattr(args, 'touch_auth', '') == 'strict'
        touch_auth = getattr(args, 'touch_auth', '')
        expect_auth = getattr(args, 'expect_auth', 'auto')
        if expect_auth == 'auto':
            if touch_auth == 'strict':
                expect_auth = 'reject'
            elif touch_auth == 'compat':
                expect_auth = 'pass' if getattr(args, 'touch_secret', '') else 'legacy'
            else:
                expect_auth = 'off'
        reject_mode = expect_auth == 'reject'
        expect_injection = not (reject_mode or hold_force_stop)
        if toggle_at > 0:
            seq_gestures = [g for g in gesture_entries if g.get('phase') != 'after_toggle']
        else:
            seq_gestures = gesture_entries
        report['checks'] += analyze_device(rect, gesture_entries, events, summary,
                                           args.inject, record_records,
                                           expect_injection=expect_injection,
                                           sequence_gestures=seq_gestures,
                                           expect_auth_failure=reject_mode)
        if toggle_at > 0:
            report['checks'] += analyze_toggle(gesture_entries, summary, record_records)
        if is_strict and expect_auth == 'reject':
            report['checks'] += analyze_strict(summary, record_records, burst_count, rapid_taps)
        elif expect_auth in ('pass', 'legacy', 'reject'):
            report['checks'] += analyze_auth(summary, record_records, expect_auth,
                                             burst_count, rapid_taps, touch_auth)
        if smoke_lifecycle and lifecycle_entries:
            if args.inject == 'record':
                downs = sum(1 for r in record_records if rec_flags(r) == FLAG_LEFTDOWN)
                report['checks'].append({'name': 'lifecycle_all_taps_injected',
                                         'ok': downs >= (1 + len(lifecycle_entries)),
                                         'detail': 'leftdown=%d taps=%d' % (downs, 1 + len(lifecycle_entries))})
            else:
                presses = sum(1 for e in events if e.get('event') == 'press' and e.get('button') == 1)
                report['checks'].append({'name': 'lifecycle_all_taps_injected',
                                         'ok': presses >= (1 + len(lifecycle_entries)),
                                         'detail': 'left_presses=%d taps=%d' % (presses, 1 + len(lifecycle_entries))})
            touch_s = (summary or {}).get('touch') if isinstance(summary, dict) else {}
            notices = int((touch_s or {}).get('notices') or 0) if isinstance(touch_s, dict) else 0
            report['checks'].append({'name': 'lifecycle_screen_notice_seen',
                                     'ok': notices >= 1,
                                     'detail': 'notices=%d (SCREEN_OFF/ON from screen receiver)' % notices})
        if hold_force_stop:
            report['checks'] += analyze_disconnect_hold(summary, record_records)
        report['checks'].append({'name': 'session_rc0', 'ok': rc == 0, 'detail': 'rc=%r' % (rc,)})
        if args.inject == 'win32':
            # The real cursor must end up exactly on the last gesture's mapped screen
            # point (before == after is possible by coincidence when a previous run
            # left the cursor there, so compare against the expected point instead).
            last_g = gesture_entries[-1] if gesture_entries else None
            exp_last = None
            if last_g:
                exp_last = last_g.get('expected_screen2') or last_g.get('expected_screen')
            exp_last = list(exp_last) if exp_last else None
            ok_cursor = (cursor_after is not None and exp_last is not None and
                         abs(cursor_after[0] - exp_last[0]) <= 3 and
                         abs(cursor_after[1] - exp_last[1]) <= 3)
            report['checks'].append({
                'name': 'cursor_moved_by_injection',
                'ok': ok_cursor,
                'detail': 'before=%r after=%r expected_last=%r moved=%r' % (
                    cursor_before, cursor_after, exp_last,
                    cursor_before != cursor_after)})
    except Exception as exc:
        report['error'] = '%s: %s' % (type(exc).__name__, exc)
        report['checks'].append({'name': 'run_completed', 'ok': False, 'detail': report['error']})
    finally:
        for p in (window_proc, session):
            if p is not None:
                try:
                    p.kill()
                except Exception:
                    pass
                try:
                    p.close_files()
                except Exception:
                    pass
        if not args.skip_cleanup:
            try:
                adb.shell('am', 'force-stop', args.component.split('/')[0])
            except Exception:
                pass
            for p in (args.port, args.touch_port):
                try:
                    adb.run('reverse', '--remove', 'tcp:%d' % p)
                except Exception:
                    pass
    report['finished_at'] = now_wall()
    report['ok'] = all(c['ok'] for c in report['checks']) and 'error' not in report
    with open(os.path.join(out_dir, 'report.json'), 'w', encoding='utf-8') as f:
        json.dump(report, f, ensure_ascii=False, indent=2)
    return report


def main(argv=None):
    ensure_dpi_aware()
    ap = argparse.ArgumentParser(description='Stage 6 touch real-device E2E runner')
    ap.add_argument('--window', action='store_true', help='internal: tkinter event window child')
    ap.add_argument('--log', default='', help='internal: event window JSONL path')
    ap.add_argument('--run', default='', help='evidence run name (default touch_<timestamp>)')
    ap.add_argument('--evidence-dir', default=os.path.join(SCRIPT_DIR, 'evidence'))
    ap.add_argument('--rect', default='300,200,900,500', help='window rect X,Y,W,H on the primary display')
    ap.add_argument('--dx-app', default=os.path.join(REPO, 'rust', 'target', 'debug', 'dx-app.exe'))
    ap.add_argument('--adb', default=os.path.join(REPO, 'tools', 'platform-tools', 'adb.exe'))
    ap.add_argument('--serial', default='')
    ap.add_argument('--component', default='com.droidextend/.MainActivity')
    ap.add_argument('--capture', default='native')
    ap.add_argument('--width', type=int, default=2560)
    ap.add_argument('--height', type=int, default=1600)
    ap.add_argument('--fps', type=int, default=120)
    ap.add_argument('--bitrate', type=int, default=40)
    ap.add_argument('--quality', type=int, default=20)
    ap.add_argument('--gop', type=int, default=0)
    ap.add_argument('--port', type=int, default=27183)
    ap.add_argument('--touch-port', type=int, default=27184)
    ap.add_argument('--inject', choices=('win32', 'record'), default='win32')
    ap.add_argument('--duration', type=float, default=0.0, help='session duration; 0 = auto')
    ap.add_argument('--settle', type=float, default=3.5)
    ap.add_argument('--start-timeout', type=float, default=15.0)
    ap.add_argument('--gestures', default=DEFAULT_GESTURES)
    ap.add_argument('--device-size', default='auto')
    ap.add_argument('--root', default=REPO)
    ap.add_argument('--confirm-device', action='store_true',
                    help='required before touching the phone/desktop (only when phone+desktop are free)')
    ap.add_argument('--skip-wake', action='store_true')
    ap.add_argument('--skip-cleanup', action='store_true')
    ap.add_argument('--no-temp-copy', action='store_true',
                    help='do not copy dx-app.exe to %%LOCALAPPDATA%%\\Temp for --inject win32')
    ap.add_argument('--loopback-only', action='store_true')
    ap.add_argument('--no-loopback', action='store_true')
    ap.add_argument('--touch-toggle-at', type=float, default=0.0,
                    help='diagnostic: toggle touch control off at SEC (session --touch-toggle-at)')
    ap.add_argument('--touch-auth', choices=('', 'off', 'compat', 'strict'), default='',
                    help='session --touch-auth mode (requires a dx-app with that flag)')
    ap.add_argument('--touch-secret', default='', help='session --touch-secret HEX (64 hex chars)')
    ap.add_argument('--device-secret', default='', help='pass --es touch_secret HEX on am start (new APK)')
    ap.add_argument('--expect-auth', choices=('auto', 'off', 'legacy', 'pass', 'reject'), default='auto',
                    help='stage 8 auth expectation: legacy=old/no-key on compat, pass=key accepted, reject=refused')
    ap.add_argument('--smoke-lifecycle', action='store_true',
                    help='stage 8: HOME background -> relaunch and SLEEP lock -> wake -> relaunch taps')
    ap.add_argument('--tap-burst', type=int, default=0,
                    help='extra taps after the normal gestures (strict rate-limit runs)')
    ap.add_argument('--tap-gap', type=float, default=0.85, help='seconds between burst taps')
    ap.add_argument('--rapid-taps', type=int, default=0,
                    help='N taps back-to-back inside ONE on-device shell script (strict auth rate-limit)')
    ap.add_argument('--rapid-gap-ms', type=float, default=60.0,
                    help='sleep between rapid taps on the device')
    ap.add_argument('--hold-force-stop', action='store_true',
                    help='hold a press then force-stop the app (disconnect while held)')
    ap.add_argument('--hold-ms', type=int, default=3000, help='hold swipe duration for --hold-force-stop')
    ap.add_argument('--force-stop-after', type=float, default=1.2,
                    help='seconds after hold start to force-stop the app')
    args = ap.parse_args(argv)
    if args.window:
        if not args.log:
            raise SystemExit('--window requires --log')
        run_window(args)
        return 0
    if not args.run:
        args.run = time.strftime('touch_%Y%m%d_%H%M%S')
    if args.loopback_only:
        out_dir = os.path.join(args.evidence_dir, args.run)
        os.makedirs(out_dir, exist_ok=True)
        desk, desktop_info = query_desktop(args.dx_app)
        if desk is None:
            print(json.dumps({'ok': False, 'error': 'input desktop failed', 'info': desktop_info}, ensure_ascii=False))
            return 1
        rect = parse_rect(args.rect)
        res = run_loopback(args.dx_app, desk, rect, out_dir)
        with open(os.path.join(out_dir, 'desktop.json'), 'w', encoding='utf-8') as f:
            json.dump(desktop_info, f, ensure_ascii=False, indent=2)
        print(json.dumps({'ok': res.get('ok'), 'dir': out_dir,
                          'checks': [{k: c[k] for k in ('name', 'ok', 'detail')} for c in res.get('checks', [])],
                          'record_count': res.get('record_count'),
                          'oracle_count': res.get('oracle_count'),
                          'multi_finger_real_device': res.get('multi_finger_real_device')}, ensure_ascii=False, indent=2))
        return 0 if res.get('ok') else 1
    if not args.confirm_device:
        print('refusing to touch the phone/desktop without --confirm-device '
              '(only run when the phone and desktop are free)', file=sys.stderr)
        return 2
    report = run_real_device(args)
    if not args.no_loopback:
        out_dir = os.path.join(args.evidence_dir, args.run)
        desk, desktop_info = query_desktop(args.dx_app)
        if desk is not None:
            rect = parse_rect(args.rect)
            lb = run_loopback(args.dx_app, desk, rect, out_dir)
            report['loopback'] = {k: lb.get(k) for k in ('ok', 'checks', 'record_count',
                                                         'oracle_count', 'diffs', 'multi_finger_real_device')}
            report['ok'] = bool(report.get('ok')) and bool(lb.get('ok'))
            with open(os.path.join(out_dir, 'report.json'), 'w', encoding='utf-8') as f:
                json.dump(report, f, ensure_ascii=False, indent=2)
    print(json.dumps({'ok': report.get('ok'), 'dir': os.path.join(args.evidence_dir, args.run),
                      'error': report.get('error'),
                      'checks': [{k: c[k] for k in ('name', 'ok', 'detail')} for c in report.get('checks', [])],
                      'loopback': (report.get('loopback') or {}).get('ok'),
                      'limitations': report.get('limitations')}, ensure_ascii=False, indent=2))
    return 0 if report.get('ok') else 1


if __name__ == '__main__':
    sys.exit(main())
