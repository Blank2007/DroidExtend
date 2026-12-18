# -*- coding: utf-8 -*-
"""Old-Python reference harness for the stage-6 touch comparison.

Loads ``host/touch.py`` into a private module instance with every Windows /
time dependency replaced by deterministic fakes:

* ``user32`` -> :class:`FakeUser32`: captures each SendInput as an InjectRecord
  ``{"flags", "dx", "dy", "data"}`` and emulates GetCursorPos /
  GetSystemMetrics / GetDoubleClickTime.  The real cursor is NEVER moved and
  no real SendInput/SetCursorPos call ever happens.
* ``physical_desktop`` / ``virtual_desktop`` -> a fixed desktop rectangle.
* ``time`` -> :class:`FakeClock` so double-click windows, the 20 ms right-click
  pause and the 30 s held-button rules are deterministic.
* optional fake ``win_display`` module for device-follow checks.

Scripts are lists of ops, each fed through the real old ``TouchServer``
state machine (``_apply_all`` / ``release`` / watchdog body):

    ("send", [("down", nx, ny), ("move", nx, ny), ("up", nx, ny)])
    ("send", [("rclick", nx, ny)])   ("send", [("scroll", dx, dy)])
    ("send", [("notice", code)])
    ("wait", seconds)                ("watchdog",)   ("release", why)
    ("disconnect",)                  ("set_rect", rect)
    ("set_device", name)             ("mark", label)

Run directly for the baseline self-check::

    python tools\\tmp\\stage6-touch\\old_reference.py
"""
import ctypes
from ctypes import wintypes
import importlib.util
import itertools
import json
import os
import sys

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
HOST = os.path.join(REPO, "host")

ACTION_DOWN, ACTION_MOVE, ACTION_UP, ACTION_SCROLL, ACTION_RCLICK, ACTION_NOTICE = 1, 2, 3, 4, 5, 6
ACTION_NAMES = {"down": ACTION_DOWN, "move": ACTION_MOVE, "up": ACTION_UP,
                "scroll": ACTION_SCROLL, "rclick": ACTION_RCLICK, "notice": ACTION_NOTICE}

FLAG_MOVE = 0x0001
FLAG_LEFTDOWN = 0x0002
FLAG_LEFTUP = 0x0004
FLAG_RIGHTDOWN = 0x0008
FLAG_RIGHTUP = 0x0010
FLAG_WHEEL = 0x0800
FLAG_HWHEEL = 0x1000
FLAG_ABSOLUTE = 0x8000
FLAG_VIRTUALDESK = 0x4000
FLAG_ABS_MOVE = FLAG_MOVE | FLAG_ABSOLUTE | FLAG_VIRTUALDESK  # 0xC001

NOTICE_SCREEN_OFF, NOTICE_SCREEN_ON, NOTICE_APP_GONE = 1, 2, 3
NOTICE_TEXT = {
    NOTICE_SCREEN_OFF: "手机熄屏了 —— 画面会停在最后一帧，点亮手机即可恢复",
    NOTICE_SCREEN_ON: "手机亮屏了",
    NOTICE_APP_GONE: "手机上的 DroidExtend 被系统关闭了 —— 投屏已中断",
}


def pack_scroll_z(dx, dy):
    return ((int(dx) & 0xFFFF) | ((int(dy) & 0xFFFF) << 16)) & 0xFFFFFFFF


def normalize_record(rec):
    """Turn a script record into the old 4-tuple ``(action, x, y, z)``."""
    if isinstance(rec, dict):
        return (int(rec["action"]), int(rec.get("x", 0)), int(rec.get("y", 0)), int(rec.get("z", 0)))
    action = rec[0]
    if isinstance(action, str):
        key = action.lower()
        if key in ("down", "move", "up", "rclick"):
            x = int(rec[1]) if len(rec) > 1 else 0
            y = int(rec[2]) if len(rec) > 2 else 0
            return (ACTION_NAMES[key], x & 0xFFFF, y & 0xFFFF, 0)
        if key == "notice":
            return (ACTION_NOTICE, int(rec[1] if len(rec) > 1 else 0) & 0xFFFF, 0, 0)
        if key == "scroll":
            dx = int(rec[1]) if len(rec) > 1 else 0
            dy = int(rec[2]) if len(rec) > 2 else 0
            return (ACTION_SCROLL, 0, 0, pack_scroll_z(dx, dy))
        raise ValueError("unknown action %r" % (action,))
    vals = [int(v) for v in rec[1:]]
    while len(vals) < 3:
        vals.append(0)
    return (int(action) & 0xFF, vals[0] & 0xFFFF, vals[1] & 0xFFFF, vals[2] & 0xFFFFFFFF)


def old_screen_point(rect, nx, ny):
    """Exact copy of old ``Injector._screen`` (float desktop pixels)."""
    x = rect["left"] + nx / 65535.0 * max(rect["width"] - 1, 1)
    y = rect["top"] + ny / 65535.0 * max(rect["height"] - 1, 1)
    return x, y


def old_abs_ticks(desktop, rect, nx, ny):
    """Exact copy of old ``Injector._move_to`` absolute 0..65535 ticks."""
    x, y = old_screen_point(rect, nx, ny)
    w = max(int(desktop["width"]) - 1, 1)
    h = max(int(desktop["height"]) - 1, 1)
    ax = int(round((x - desktop["left"]) * 65535.0 / w))
    ay = int(round((y - desktop["top"]) * 65535.0 / h))
    return max(0, min(65535, ax)), max(0, min(65535, ay))


def map_point(desktop, rect, nx, ny):
    """Screen pixel + abs tick the old injector computes for one point."""
    x, y = old_screen_point(rect, nx, ny)
    ax, ay = old_abs_ticks(desktop, rect, nx, ny)
    return {"x": x, "y": y, "dx": ax, "dy": ay}


def decode_abs(desktop, ax, ay):
    """Screen pixel an absolute tick lands on (what GetCursorPos should report)."""
    w = max(int(desktop["width"]) - 1, 1)
    h = max(int(desktop["height"]) - 1, 1)
    return (desktop["left"] + int(round(ax * w / 65535.0)),
            desktop["top"] + int(round(ay * h / 65535.0)))


class FakeClock(object):
    """Deterministic stand-in for the ``time`` module inside touch.py."""
    def __init__(self, start=1000.0):
        self.t = float(start)
    def monotonic(self):
        return self.t
    def sleep(self, seconds):
        self.t += float(seconds)
    def time(self):
        return self.t
    def advance(self, seconds):
        self.t += float(seconds)


class FakeUser32(object):
    """Captures SendInput calls and answers the cursor/desktop queries."""
    def __init__(self, mod, desktop, double_click_ms=500, cursor_mode="follow", send_ok=True):
        self.mod = mod
        self.desktop = dict(desktop)
        self.double_click_ms = int(double_click_ms)
        self.cursor_mode = cursor_mode
        self.send_ok = send_ok
        self.calls = []
        self.failed_calls = []
        self.cursor = (0, 0)
        self.cursor_queries = 0
    def SendInput(self, n, ptr, size):
        inp = ctypes.cast(ptr, ctypes.POINTER(self.mod.INPUT)).contents
        mi = inp.u.mi
        rec = {"flags": int(mi.dwFlags), "dx": int(mi.dx),
               "dy": int(mi.dy), "data": int(mi.mouseData)}
        if not self.send_ok:
            self.failed_calls.append(rec)
            return 0
        self.calls.append(rec)
        if (rec["flags"] & FLAG_MOVE) and (rec["flags"] & FLAG_ABSOLUTE):
            if self.cursor_mode == "follow":
                self.cursor = decode_abs(self.desktop, rec["dx"], rec["dy"])
        return 1
    def GetCursorPos(self, ptr):
        self.cursor_queries += 1
        if self.cursor_mode == "fail":
            return 0
        pt = ctypes.cast(ptr, ctypes.POINTER(wintypes.POINT)).contents
        pt.x, pt.y = self.cursor
        return 1
    def GetSystemMetrics(self, index):
        return {76: self.desktop["left"], 77: self.desktop["top"],
                78: self.desktop["width"], 79: self.desktop["height"]}.get(int(index), 0)
    def GetDoubleClickTime(self):
        return self.double_click_ms


class FakeWinDisplay(object):
    """Stand-in for host/win_display.py (only the two functions touch.py uses)."""
    def __init__(self, monitors=None, rects=None):
        self.monitors = [dict(m) for m in (monitors or [])]
        self.rects = {str(k): dict(v) for k, v in (rects or {}).items()}
    def live_monitors(self):
        return [dict(m) for m in self.monitors]
    def desktop_rect(self, name):
        r = self.rects.get(str(name))
        return dict(r) if r else None


_LOAD_SEQ = itertools.count(1)


def load_touch_module():
    """Import host/touch.py into a fresh private module (no shared state)."""
    path = os.path.join(HOST, "touch.py")
    name = "stage6_old_touch_%d" % next(_LOAD_SEQ)
    spec = importlib.util.spec_from_file_location(name, path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


class OldTouchHarness(object):
    """The old host/touch.py Injector + TouchServer over deterministic fakes."""

    def __init__(self, desktop, rect=None, device=None, double_click_ms=500,
                 stuck_after=30.0, cursor_mode="follow", send_ok=True,
                 win_display=None, clock=None, log=None):
        self.mod = load_touch_module()
        self.desktop = dict(desktop)
        self.rect = dict(rect) if rect else None
        self.device = device
        self.clock = clock or FakeClock()
        self.logs = []
        self.notices = []
        self.marks = {}
        self._log_listener = log
        self._saved_win_display = None
        self._had_win_display = False
        if win_display is not None:
            self._had_win_display = "win_display" in sys.modules
            self._saved_win_display = sys.modules.get("win_display")
            sys.modules["win_display"] = win_display
        mod = self.mod
        self.user32 = FakeUser32(mod, self.desktop, double_click_ms=double_click_ms,
                                 cursor_mode=cursor_mode, send_ok=send_ok)
        mod.user32 = self.user32
        mod.time = self.clock
        mod.STUCK_AFTER = float(stuck_after)
        mod._DCLICK_TIME = None
        mod.physical_desktop = lambda: dict(self.desktop)
        mod.virtual_desktop = lambda: dict(self.desktop)
        self._log = self._make_log()
        self.injector = mod.Injector(self.rect, self.device, log=self._log)
        self.server = mod.TouchServer(self.rect, self.device, port=0, log=self._log,
                                      on_notice=self._on_notice, injector=self.injector)

    def _make_log(self):
        def _log(msg):
            self.logs.append(msg)
            if self._log_listener is not None:
                self._log_listener(msg)
        return _log

    def _on_notice(self, code, msg):
        self.notices.append((int(code), msg))

    # ------------------------------------------------------------- driving
    def feed(self, records):
        """Apply one recv() batch of records through the old _apply_all."""
        self.server._apply_all([normalize_record(r) for r in records])

    def advance(self, seconds):
        self.clock.advance(float(seconds))

    def watchdog_tick(self):
        """Body of the old TouchServer._watchdog loop (one 2 s tick)."""
        if self.injector.held_for() > self.mod.STUCK_AFTER:
            self.injector.release("手机长时间没有动作")

    def release(self, why=""):
        return self.server.release(why)

    def disconnect(self):
        """The finally block of the old TouchServer._read thread."""
        self.server.release("手机断开")
        self.logs.append("触摸通道已断开")

    def run_script(self, script):
        for op in script:
            if isinstance(op, str):
                op = (op,)
            kind = op[0]
            if kind == "send":
                self.feed(op[1])
            elif kind == "wait":
                self.advance(op[1])
            elif kind == "watchdog":
                self.watchdog_tick()
            elif kind == "release":
                self.release(op[1] if len(op) > 1 else "")
            elif kind == "disconnect":
                self.disconnect()
            elif kind == "set_rect":
                self.server.set_rect(op[1])
            elif kind == "set_device":
                self.server.set_device(op[1])
            elif kind == "mark":
                self.marks[op[1]] = len(self.user32.calls)
            else:
                raise ValueError("unknown script op %r" % (op,))
        return self.result()

    def result(self):
        moves = []
        for rec in self.user32.calls:
            if (rec["flags"] & FLAG_MOVE) and (rec["flags"] & FLAG_ABSOLUTE):
                sx, sy = decode_abs(self.desktop, rec["dx"], rec["dy"])
                moves.append({"flags": rec["flags"], "ax": rec["dx"], "ay": rec["dy"],
                              "screen_x": sx, "screen_y": sy})
        stats = dict(self.server.stats)
        normalized = {
            "events": stats.get("events", 0),
            "notices": stats.get("notices", 0),
            "received": stats.get("received", 0),
            "merged": stats.get("merged", 0),
            "double_clicks": stats.get("double", 0),
        }
        return {
            "records": [dict(c) for c in self.user32.calls],
            "failed_calls": [dict(c) for c in self.user32.failed_calls],
            "moves": moves,
            "logs": list(self.logs),
            "notices": [{"code": c, "message": m} for c, m in self.notices],
            "stats": stats,
            "stats_normalized": normalized,
            "marks": dict(self.marks),
            "held_for": self.injector.held_for(),
            "down": bool(self.injector._down),
            "wheel_left": self.injector._wheel,
            "hwheel_left": self.injector._hwheel,
            "desktop": dict(self.desktop),
            "rect": dict(self.injector.rect) if self.injector.rect else None,
            "device": self.injector.device,
            "clock": self.clock.t,
            "cursor": list(self.user32.cursor),
        }

    def close(self):
        if self._had_win_display:
            sys.modules["win_display"] = self._saved_win_display
        else:
            sys.modules.pop("win_display", None)

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()
        return False


def run_script(script, desktop, rect=None, device=None, double_click_ms=500,
               stuck_after=30.0, cursor_mode="follow", send_ok=True, win_display=None):
    """One-shot helper: run ``script`` and return the result dict."""
    with OldTouchHarness(desktop, rect=rect, device=device, double_click_ms=double_click_ms,
                         stuck_after=stuck_after, cursor_mode=cursor_mode,
                         send_ok=send_ok, win_display=win_display) as harness:
        return harness.run_script(script)


# ------------------------------------------------------------ gesture scripts
def gesture_tap(nx, ny):
    return [("send", [("down", nx, ny), ("up", nx, ny)])]


def gesture_double_tap(nx, ny, jitter_x=500, jitter_y=-300):
    """Two taps inside the double-click window; the 2nd lands a few ticks off."""
    x2, y2 = min(65535, nx + jitter_x), max(0, ny + jitter_y)
    return [("send", [("down", nx, ny), ("up", nx, ny),
                      ("down", x2, y2), ("up", x2, y2)])]


def gesture_drag(nx1, ny1, nx2, ny2, steps=5):
    recs = [("down", nx1, ny1)]
    for i in range(1, steps + 1):
        recs.append(("move", int(round(nx1 + (nx2 - nx1) * i / steps)),
                     int(round(ny1 + (ny2 - ny1) * i / steps))))
    recs.append(("up", nx2, ny2))
    return [("send", recs)]


def gesture_right_click(nx, ny):
    return [("send", [("rclick", nx, ny)])]


def gesture_long_press(nx, ny):
    """What MainActivity sends for a long press: UP then RCLICK at the down point."""
    return [("send", [("down", nx, ny), ("up", nx, ny), ("rclick", nx, ny)])]


def gesture_two_finger_scroll(parts):
    """parts is a list of (dx, dy) scroll records; each is a separate event."""
    return [("send", [("scroll", dx, dy) for dx, dy in parts])]


def gesture_held_scroll_release(nx=2000, ny=3000, wait_after=0.2):
    return [("send", [("down", nx, ny)]), ("wait", wait_after),
            ("send", [("scroll", 0, 80)])]


def gesture_release_why(nx=2000, ny=3000, why="测试重置"):
    return [("send", [("down", nx, ny)]), ("release", why)]


def gesture_watchdog_release(nx=2000, ny=3000, wait=0.4):
    return [("send", [("down", nx, ny)]), ("wait", wait), ("watchdog",)]


def equivalence_script():
    """Canonical sequence compared with dx-app input serve --inject record.

    Drive the Rust side with --double-click-ms 500 --stuck-after 0.2
    --watchdog-ms 60000 --auth off --inject record --duration 2.6:
    every ("send", ...) is one TCP write (one recv chunk, one _apply_all
    batch), ("wait", s) is a real sleep there and a virtual clock advance
    here, and ("disconnect",) closes the phone socket.  Ops that only exist
    in the Python harness (watchdog, release(why)) are deliberately absent:
    on the Rust side those paths are triggered by the server itself and are
    covered by dedicated tests (watchdog / takeover / stop / disconnect).
    """
    ops = []
    ops += gesture_tap(1000, 2000)
    ops += [("wait", 0.05)]
    ops += gesture_drag(3000, 3000, 9000, 12000, steps=4)
    ops += [("wait", 0.05)]
    ops += gesture_right_click(20000, 30000)
    ops += [("wait", 0.05)]
    ops += gesture_long_press(25000, 35000)
    ops += [("wait", 0.05)]
    ops += gesture_double_tap(40000, 50000)
    ops += [("wait", 0.05)]
    for batch in scroll_script_batches():
        ops += [("send", batch), ("wait", 0.05)]
    # drag in progress (0 < held < stuck_after): scroll is ignored
    ops += [("send", [("down", 5000, 5000)]), ("wait", 0.05),
            ("send", [("scroll", 0, 100)]), ("wait", 0.05),
            ("send", [("up", 5000, 5000)]), ("wait", 0.05)]
    # held past stuck_after: the scroll releases the stale press, then turns
    # into two WHEEL notches (the release cleared the accumulators first)
    ops += [("send", [("down", 6000, 6000)]), ("wait", 0.4),
            ("send", [("scroll", 0, 80)]), ("wait", 0.05)]
    # notices (strong typed), sent while connected
    for code in (NOTICE_SCREEN_OFF, NOTICE_SCREEN_ON, NOTICE_APP_GONE, 99):
        ops += [("send", [("notice", code)]), ("wait", 0.05)]
    # disconnect while a press is held -> release("手机断开") -> LEFTUP
    ops += [("send", [("down", 7000, 7000)]), ("wait", 0.05), ("disconnect",)]
    return ops


def scroll_script_batches():
    """Ordered SCROLL batches exercising accumulation and remainder carry."""
    return [
        [("scroll", 0, 25), ("scroll", 0, 25)],          # 50 -> WHEEL +120, rem 10
        [("scroll", 0, 30)],                              # 40 -> WHEEL +120, rem 0
        [("scroll", 0, -45)],                             # -45 -> WHEEL -120, rem -5
        [("scroll", 0, -35)],                             # -40 -> WHEEL -120, rem 0
        [("scroll", 15, 0), ("scroll", 15, 0), ("scroll", 15, 0)],  # 45 -> HWHEEL +120, rem 5
        [("scroll", -25, 0), ("scroll", -25, 0)],         # -45 -> HWHEEL -120, rem -5
        [("scroll", 15, 0), ("scroll", 20, 45)],          # wheel 45 -> WHEEL +120 (rem 5); hwheel 10
        [("scroll", 30, 0)],                              # hwheel 40 -> HWHEEL +120, rem 0
        [("scroll", 0, -10)],                             # rem 5-10 = -5 -> nothing
    ]


# ----------------------------------------------------------------- baseline
def baseline_checks():
    """Verify the old host/touch.py behaviour this harness builds on."""
    checks = []

    def check(name, ok, detail=""):
        checks.append((name, bool(ok), str(detail)))

    desktop = {"left": 0, "top": 0, "width": 2560, "height": 1600}
    rect = {"left": 0, "top": 0, "width": 2560, "height": 1600}

    # --- coordinate mapping
    mp = map_point(desktop, rect, 0, 0)
    check("map top-left = rect origin", (mp["dx"], mp["dy"]) == (0, 0), mp)
    mp = map_point(desktop, rect, 65535, 65535)
    check("map bottom-right = 65535 ticks", (mp["dx"], mp["dy"]) == (65535, 65535), mp)
    mp = map_point(desktop, rect, 32768, 32768)
    check("map 32768 rounds within 1 tick", abs(mp["x"] - 1280.0) <= 1.0 and abs(mp["dx"] - 32768) <= 1, mp)
    off = {"left": 100, "top": 50, "width": 1000, "height": 500}
    r2 = {"left": 200, "top": 100, "width": 400, "height": 200}
    mp2 = map_point(off, r2, 32768, 32768)
    check("map sub-rect centre", abs(mp2["x"] - 399.5) <= 0.05 and abs(mp2["y"] - 199.5) <= 0.05, mp2)
    check("abs tick for sub-rect centre", mp2["dx"] == int(round((mp2["x"] - 100) * 65535.0 / 999)), mp2)

    # --- tap: MOVE, LEFTDOWN, MOVE, LEFTUP
    res = run_script(gesture_tap(1000, 2000), desktop, rect)
    flags = [r["flags"] for r in res["records"]]
    check("tap = MOVE,LEFTDOWN,MOVE,LEFTUP", flags == [FLAG_ABS_MOVE, FLAG_LEFTDOWN, FLAG_ABS_MOVE, FLAG_LEFTUP], flags)
    ax, ay = old_abs_ticks(desktop, rect, 1000, 2000)
    check("tap abs coords match map", (res["records"][0]["dx"], res["records"][0]["dy"]) == (ax, ay))
    check("tap screen coords available", res["moves"][0]["screen_x"] == decode_abs(desktop, ax, ay)[0], res["moves"][:1])

    # --- drag with MOVE folding
    res = run_script([("send", [("down", 100, 100), ("move", 200, 200), ("move", 300, 300),
                                ("move", 400, 400), ("up", 500, 500)])], desktop, rect)
    flags = [r["flags"] for r in res["records"]]
    check("drag folds moves to newest", flags == [FLAG_ABS_MOVE, FLAG_LEFTDOWN, FLAG_ABS_MOVE, FLAG_ABS_MOVE, FLAG_LEFTUP], flags)
    check("drag merged count", res["stats"]["merged"] == 2 and res["stats"]["received"] == 5, res["stats"])
    mid = old_abs_ticks(desktop, rect, 400, 400)
    check("folded move is the newest one", (res["records"][2]["dx"], res["records"][2]["dy"]) == mid, res["records"][2])

    # --- double tap snaps
    res = run_script(gesture_double_tap(40000, 50000), desktop, rect)
    first = old_abs_ticks(desktop, rect, 40000, 50000)
    second_down = res["records"][4]
    check("double tap second press snaps to first", (second_down["dx"], second_down["dy"]) == first, (second_down, first))
    check("double tap counted", res["stats"]["double"] == 1, res["stats"])

    # --- right click has a 20 ms pause and RIGHTDOWN/RIGHTUP
    res = run_script(gesture_right_click(20000, 30000), desktop, rect)
    flags = [r["flags"] for r in res["records"]]
    check("right click flags", flags == [FLAG_ABS_MOVE, FLAG_RIGHTDOWN, FLAG_RIGHTUP], flags)
    check("right click sleeps 20 ms", abs(res["clock"] - 1000.02) < 1e-9, res["clock"])

    # --- long press = UP then RCLICK at the same point
    res = run_script(gesture_long_press(25000, 35000), desktop, rect)
    flags = [r["flags"] for r in res["records"]]
    check("long press flags", flags == [FLAG_ABS_MOVE, FLAG_LEFTDOWN, FLAG_ABS_MOVE, FLAG_LEFTUP,
                                         FLAG_ABS_MOVE, FLAG_RIGHTDOWN, FLAG_RIGHTUP], flags)

    # --- scroll accumulation, vertical first then horizontal
    res = run_script(gesture_two_finger_scroll([(0, 25), (0, 25), (0, 25), (0, 25),
                                                (15, 0), (15, 0), (15, 0)]), desktop, rect)
    wheels = [(r["flags"], r["data"]) for r in res["records"]]
    check("scroll accumulates 40-unit steps",
          wheels == [(FLAG_WHEEL, 120), (FLAG_WHEEL, 120), (FLAG_HWHEEL, 120)], wheels)
    check("scroll remainders carried", abs(res["wheel_left"] - 20.0) < 1e-9 and abs(res["hwheel_left"] - 5.0) < 1e-9,
          (res["wheel_left"], res["hwheel_left"]))
    res = run_script(gesture_two_finger_scroll([(-80, -80)]), desktop, rect)
    wheels = [(r["flags"], r["data"]) for r in res["records"]]
    check("negative scroll data is u32 two's complement",
          wheels == [(FLAG_WHEEL, 4294967176), (FLAG_WHEEL, 4294967176),
                     (FLAG_HWHEEL, 4294967176), (FLAG_HWHEEL, 4294967176)], wheels)
    # mixed: vertical emits before horizontal in the same call
    res = run_script(gesture_two_finger_scroll([(50, 45)]), desktop, rect)
    wheels = [(r["flags"], r["data"]) for r in res["records"]]
    check("vertical before horizontal in one scroll",
          wheels == [(FLAG_WHEEL, 120), (FLAG_HWHEEL, 120)], wheels)

    # --- scroll while dragging is ignored; held past stuck_after releases first
    res = run_script([("send", [("down", 5000, 5000)]), ("wait", 0.05),
                      ("send", [("scroll", 0, 100)]), ("send", [("up", 5000, 5000)])],
                     desktop, rect, stuck_after=0.15)
    flags = [r["flags"] for r in res["records"]]
    check("scroll during drag ignored", FLAG_WHEEL not in flags and FLAG_HWHEEL not in flags, flags)
    # quirk: with zero elapsed time held_for() is 0.0, so the guard 0 < held < STUCK_AFTER
    # does not fire and the scroll is injected.  Rust uses ms timestamps; never rely
    # on a zero wait between DOWN and SCROLL in the equivalence script.
    res = run_script([("send", [("down", 5000, 5000), ("scroll", 0, 100)])], desktop, rect, stuck_after=0.15)
    check("scroll at held_for()==0 is not a drag (old quirk)",
          FLAG_WHEEL in [r["flags"] for r in res["records"]], res["records"])
    res = run_script(gesture_held_scroll_release(), desktop, rect, stuck_after=0.15)
    flags = [r["flags"] for r in res["records"]]
    check("held past stuck_after releases before scrolling",
          flags == [FLAG_ABS_MOVE, FLAG_LEFTDOWN, FLAG_LEFTUP, FLAG_WHEEL, FLAG_WHEEL], flags)
    check("stuck scroll release log",
          "触摸手势已被重置（按住超过 0 秒没有动作）" in res["logs"], res["logs"])

    # --- release(why) and second release no-op
    res = run_script(gesture_release_why(why="测试重置") + [("release", ""), ("release", "")], desktop, rect)
    flags = [r["flags"] for r in res["records"]]
    check("release(why) sends one LEFTUP", flags == [FLAG_ABS_MOVE, FLAG_LEFTDOWN, FLAG_LEFTUP], flags)
    check("release(why) logs reason", "触摸手势已被重置（测试重置）" in res["logs"], res["logs"])
    res = run_script([("release", "")], desktop, rect)
    check("release while up sends nothing", res["records"] == [] and res["logs"] == [], res)

    # --- watchdog release
    res = run_script(gesture_watchdog_release(wait=0.4), desktop, rect, stuck_after=0.15)
    flags = [r["flags"] for r in res["records"]]
    check("watchdog releases held press", flags == [FLAG_ABS_MOVE, FLAG_LEFTDOWN, FLAG_LEFTUP], flags)
    check("watchdog release log", "触摸手势已被重置（手机长时间没有动作）" in res["logs"], res["logs"])

    # --- notices
    res = run_script([("send", [("notice", NOTICE_SCREEN_OFF), ("notice", NOTICE_SCREEN_ON),
                                ("notice", NOTICE_APP_GONE), ("notice", 99)])], desktop, rect)
    msgs = [n["message"] for n in res["notices"]]
    check("notices logged with contract text", msgs == [NOTICE_TEXT[1], NOTICE_TEXT[2], NOTICE_TEXT[3], "手机发来通知 99"], msgs)
    check("notices stats", res["stats"]["notices"] == 4 and res["records"] == [], res["stats"])

    # --- SendInput rejection (UIPI) is logged once
    res = run_script(gesture_tap(1000, 2000), desktop, rect, send_ok=False)
    check("SendInput 0 logged once", sum(1 for m in res["logs"] if "系统拒绝了触摸注入" in m) == 1, res["logs"])
    check("rejected calls not counted as records", res["records"] == [] and len(res["failed_calls"]) == 4, res["failed_calls"])

    # --- frozen cursor detection: 8 frozen moves while held -> release
    # one MOVE per batch (batches fold) so frozen increments on each _move_to
    ops = [("send", [("down", 1000, 1000)])]
    for i in range(1, 9):
        ops.append(("send", [("move", 1000 + i * 100, 1000)]))
    res = run_script(ops, desktop, rect, cursor_mode="stuck")
    flags = [r["flags"] for r in res["records"]]
    expect = [FLAG_ABS_MOVE, FLAG_LEFTDOWN] + [FLAG_ABS_MOVE] * 7 + [FLAG_LEFTUP, FLAG_ABS_MOVE]
    check("frozen detection releases held button",
          flags == expect and "触摸被系统吞掉了" in " ".join(res["logs"]), (flags, res["logs"]))
    res = run_script(ops, desktop, rect, cursor_mode="follow")
    check("follow cursor never trips frozen detection",
          FLAG_LEFTUP not in [r["flags"] for r in res["records"][:-1]] and not any("吞噬" in m or "吞掉" in m for m in res["logs"]))

    # --- device follow after TTL
    fake_wd = FakeWinDisplay(monitors=[{"name": "MON-A", "left": 100, "top": 200, "width": 800, "height": 600}],
                             rects={"MON-A": {"left": 100, "top": 200, "width": 800, "height": 600}})
    with OldTouchHarness(desktop, rect={"left": 0, "top": 0, "width": 10, "height": 10},
                         device="MON-A", win_display=fake_wd) as h:
        res = h.run_script([("send", [("move", 32768, 32768)]), ("wait", 1.2), ("send", [("move", 0, 0)])])
    check("device follow heals stale rect", abs(res["rect"]["width"] - 800) == 0 and res["rect"]["left"] == 100, res["rect"])
    check("device follow logs move", any("触摸坐标已跟随显示器移动到 100,200 800x600" in m for m in res["logs"]), res["logs"])

    # --- canonical equivalence script executes cleanly
    res = run_script(equivalence_script(), desktop, rect, stuck_after=0.15)
    check("equivalence script produces records", len(res["records"]) > 20, len(res["records"]))
    check("equivalence script has no injector errors", not any("注入输入失败" in m for m in res["logs"]), res["logs"])
    check("equivalence script final state is released", res["down"] is False and res["held_for"] == 0.0, res["down"])
    check("equivalence script double tap counted once", res["stats"]["double"] == 1, res["stats"])
    check("equivalence script notices recorded", [n["code"] for n in res["notices"]] == [1, 2, 3, 99], res["notices"])
    check("equivalence script disconnect releases held press",
          "触摸手势已被重置（手机断开）" in res["logs"] and "触摸通道已断开" in res["logs"], res["logs"])
    check("equivalence script stuck scroll release logged",
          "触摸手势已被重置（按住超过 0 秒没有动作）" in res["logs"], res["logs"])
    check("equivalence script keeps no leftover accumulators", res["wheel_left"] == 0.0 and res["hwheel_left"] == 0.0,
          (res["wheel_left"], res["hwheel_left"]))
    return checks


def main(argv=None):
    argv = list(sys.argv[1:] if argv is None else argv)
    checks = baseline_checks()
    failed = sum(1 for _, ok, _ in checks if not ok)
    if "--json" in argv:
        print(json.dumps([{"name": n, "ok": ok, "detail": d} for n, ok, d in checks], ensure_ascii=False, indent=2))
    else:
        for name, ok, detail in checks:
            print("%-58s %s %s" % (name, "PASS" if ok else "FAIL", "" if ok else detail))
        print()
        print("old_reference baseline: %d passed, %d failed" % (len(checks) - failed, failed))
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
