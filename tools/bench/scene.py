"""Full-screen test pattern for stage-0 static and dynamic content modes.

Launched by ``tools/bench/run_p0.py`` sized and positioned to the virtual
display rect.  The pattern has large moving bars, a moving block, a changing
five-digit counter, colour swatches and two calibration patches.  Static mode
``--mode static`` draws a still picture and keeps the window up, plus a 1 Hz
8x8 heartbeat square outside the calibration patches: DXGI Desktop Duplication
only delivers a fresh frame when the desktop changes, and the native capture
needs at least one fresh frame after its skipped priming frame before it can
repeat the last picture.  Without the heartbeat a completely still virtual
screen starves the native capture (see ``HEARTBEAT_*`` below).  Dynamic mode
adds ``--anim`` and redraws at ~60 fps so a stalled decoder or a frozen frame
is visible instead of hiding behind a still desktop.

Both modes run as a borderless topmost Tk window covering the target rect.
Before the ready file is written the window is checked for real visibility:
mapped + topmost + exact window rect + monitor containing (or exactly equal
to) the target rect + calibration pixels sampled from the actual screen with
GDI BitBlt.  A ready file with ``verified: false`` is written at the timeout so
the runner can report exactly which check failed instead of hanging.

Usage:
  python -B tools/bench/scene.py --left 0 --top 0 --width 2560 --height 1600 \
      --anim --duration 90 --ready-file D:/bench_out/.../scene.ready

Runs standalone with plain Tkinter plus ctypes (no repository imports).
"""
from __future__ import annotations

import argparse
import ctypes
import ctypes.wintypes as wt
import json
import math
import os
import random
import sys
import time

DEFAULT_TITLE = "DroidExtend bench pattern"
PATCH = 64
QUAD = 32
# Two 64x64 calibration patches (top-left and bottom-right of the window),
# each as four 32x32 quadrants.  Values are CSS hex + expected RGB; the
# verification code samples the centre of every quadrant from the screen.
CALIB_QUADS = [
    {"corner": "tl", "dx": 0, "dy": 0, "color": "#ff00ff", "rgb": (255, 0, 255)},
    {"corner": "tl", "dx": 32, "dy": 0, "color": "#00ff00", "rgb": (0, 255, 0)},
    {"corner": "tl", "dx": 0, "dy": 32, "color": "#00ffff", "rgb": (0, 255, 255)},
    {"corner": "tl", "dx": 32, "dy": 32, "color": "#ffff00", "rgb": (255, 255, 0)},
    {"corner": "br", "dx": 0, "dy": 0, "color": "#ff0000", "rgb": (255, 0, 0)},
    {"corner": "br", "dx": 32, "dy": 0, "color": "#0000ff", "rgb": (0, 0, 255)},
    {"corner": "br", "dx": 0, "dy": 32, "color": "#ffffff", "rgb": (255, 255, 255)},
    {"corner": "br", "dx": 32, "dy": 32, "color": "#000000", "rgb": (0, 0, 0)},
]

# Static mode heartbeat.  DXGI Desktop Duplication only hands over a frame when
# something on the duplicated desktop changed; a still virtual screen with no
# clock, cursor or animation produces no fresh frame after the priming one, and
# DroidCapture drops that priming frame without marking the content usable.  A
# tiny colour-cycling square gives the duplication at least one fresh frame per
# second while keeping the pattern visually static.  It sits 24 px above and
# left of the bottom-right calibration patch and never touches either patch.
HEARTBEAT_SIZE = 8
HEARTBEAT_FIRST_MS = 250
HEARTBEAT_INTERVAL_MS = 1000
HEARTBEAT_MARGIN = 24
HEARTBEAT_PALETTE = ("#ffffff", "#ff5252", "#40c4ff", "#ffd740")


def heartbeat_rect(width, height):
    """Return the 8x8 heartbeat square geometry for a WxH window."""
    x0 = int(width) - PATCH - HEARTBEAT_MARGIN - HEARTBEAT_SIZE
    y0 = int(height) - PATCH - HEARTBEAT_MARGIN - HEARTBEAT_SIZE
    return {
        "x": max(0, x0), "y": max(0, y0),
        "x1": max(HEARTBEAT_SIZE, x0 + HEARTBEAT_SIZE),
        "y1": max(HEARTBEAT_SIZE, y0 + HEARTBEAT_SIZE),
        "size": HEARTBEAT_SIZE,
        "first_ms": HEARTBEAT_FIRST_MS,
        "interval_ms": HEARTBEAT_INTERVAL_MS,
        "palette": list(HEARTBEAT_PALETTE),
        "touches_calibration": False,
    }


_DPI_MODE = None


def _dpi_aware():
    """Make this process see real pixels; returns the awareness mode once.

    Must run before any Win32 coordinate is read or Tk window is created.
    The result is cached: a second SetProcessDpiAwarenessContext call fails
    with ERROR_ACCESS_DENIED once awareness is already set, so re-probing
    would wrongly report "none".  Any tool that imports scene.py (notably
    run_p0.py) calls this at import time, mirroring host/win_display.py.
    """
    global _DPI_MODE
    if _DPI_MODE is not None:
        return _DPI_MODE
    if os.name != "nt":
        _DPI_MODE = "none"
        return _DPI_MODE
    try:
        if ctypes.windll.user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4)):
            _DPI_MODE = "per-monitor-v2"
            return _DPI_MODE
    except Exception:
        pass
    try:
        shcore = ctypes.windll.shcore
        if shcore.SetProcessDpiAwareness(2) == 0:   # PROCESS_PER_MONITOR_DPI_AWARE
            _DPI_MODE = "per-monitor"
            return _DPI_MODE
    except Exception:
        pass
    try:
        if ctypes.windll.user32.SetProcessDPIAware():
            _DPI_MODE = "system"
            return _DPI_MODE
    except Exception:
        pass
    _DPI_MODE = "none"
    return _DPI_MODE


def _write_ready(path, payload):
    if not path:
        return
    d = os.path.dirname(os.path.abspath(path))
    if d:
        os.makedirs(d, exist_ok=True)
    tmp = path + ".tmp"
    try:
        with open(tmp, "w", encoding="utf-8", newline="\n") as f:
            json.dump(payload, f, ensure_ascii=False, indent=2)
            f.write("\n")
        os.replace(tmp, path)
    except OSError:
        pass


def _grab_bgra(x, y, w, h):
    """Read a wxh screen rectangle with GDI BitBlt; returns top-down BGRA bytes."""
    user32 = ctypes.windll.user32
    gdi32 = ctypes.windll.gdi32
    user32.GetDC.restype = wt.HDC
    user32.GetDC.argtypes = [wt.HWND]
    gdi32.CreateCompatibleDC.restype = wt.HDC
    gdi32.CreateCompatibleDC.argtypes = [wt.HDC]
    gdi32.CreateCompatibleBitmap.restype = wt.HBITMAP
    gdi32.CreateCompatibleBitmap.argtypes = [wt.HDC, ctypes.c_int, ctypes.c_int]
    gdi32.SelectObject.restype = wt.HGDIOBJ
    gdi32.SelectObject.argtypes = [wt.HDC, wt.HGDIOBJ]
    gdi32.BitBlt.argtypes = [wt.HDC, ctypes.c_int, ctypes.c_int, ctypes.c_int,
                            ctypes.c_int, wt.HDC, ctypes.c_int, ctypes.c_int, wt.DWORD]
    gdi32.GetDIBits.argtypes = [wt.HDC, wt.HBITMAP, wt.UINT, wt.UINT,
                                ctypes.c_void_p, ctypes.c_void_p, wt.UINT]
    gdi32.DeleteObject.argtypes = [wt.HGDIOBJ]
    gdi32.DeleteDC.argtypes = [wt.HDC]
    user32.ReleaseDC.argtypes = [wt.HWND, wt.HDC]

    class BITMAPINFOHEADER(ctypes.Structure):
        _fields_ = [
            ("biSize", wt.DWORD), ("biWidth", wt.LONG), ("biHeight", wt.LONG),
            ("biPlanes", wt.WORD), ("biBitCount", wt.WORD),
            ("biCompression", wt.DWORD), ("biSizeImage", wt.DWORD),
            ("biXPelsPerMeter", wt.LONG), ("biYPelsPerMeter", wt.LONG),
            ("biClrUsed", wt.DWORD), ("biClrImportant", wt.DWORD),
        ]

    hdc = user32.GetDC(0)
    mem = gdi32.CreateCompatibleDC(hdc)
    bmp = gdi32.CreateCompatibleBitmap(hdc, max(1, w), max(1, h))
    old = gdi32.SelectObject(mem, bmp)
    try:
        ok = gdi32.BitBlt(mem, 0, 0, w, h, hdc, x, y, 0x00CC0020)  # SRCCOPY
        if not ok:
            raise OSError("BitBlt failed")
        bi = BITMAPINFOHEADER()
        bi.biSize = ctypes.sizeof(BITMAPINFOHEADER)
        bi.biWidth = w
        bi.biHeight = -h  # top-down rows
        bi.biPlanes = 1
        bi.biBitCount = 32
        bi.biCompression = 0  # BI_RGB
        buf = ctypes.create_string_buffer(w * h * 4)
        got = gdi32.GetDIBits(mem, bmp, 0, h, buf, ctypes.byref(bi), 0)
        if got != h:
            raise OSError("GetDIBits returned %s rows, expected %s" % (got, h))
        return buf.raw
    finally:
        try:
            gdi32.SelectObject(mem, old)
            gdi32.DeleteObject(bmp)
            gdi32.DeleteDC(mem)
            user32.ReleaseDC(0, hdc)
        except Exception:
            pass


def verify_visible(title, left, top, width, height, require_monitor_exact=False,
                   tolerance=48.0, hwnd_override=None, pixel_check=True):
    """Verify a scene window really is on screen at the target rectangle.

    Returns a JSON-serialisable dict.  ``verified`` is true only when every
    check passes: window found, visible, topmost, exact rectangle, on a monitor
    that contains the rectangle (or equals it when ``require_monitor_exact``),
    and all eight calibration pixels match their expected colours.
    """
    out = {
        "verified": False, "hwnd": None, "title": title,
        "expected_rect": [int(left), int(top), int(left + width), int(top + height)],
        "rect": None, "monitor": None, "monitor_primary": None,
        "visible": False, "topmost": False, "rect_ok": False, "monitor_ok": False,
        "pixel_ok": False, "require_monitor_exact": bool(require_monitor_exact),
        "tolerance": float(tolerance), "pixels": [], "checks": {}, "error": None,
    }
    if os.name != "nt":
        out["error"] = "scene visibility verification requires Windows"
        return out
    # Callers other than scene.main() may not have set DPI awareness yet;
    # without it GetWindowRect/GDI BitBlt return virtualised coordinates and
    # a window on a non-primary monitor no longer matches its real rect.
    _dpi_aware()
    try:
        user32 = ctypes.windll.user32
        user32.FindWindowW.restype = wt.HWND
        user32.FindWindowW.argtypes = [wt.LPCWSTR, wt.LPCWSTR]
        user32.GetWindowRect.argtypes = [wt.HWND, ctypes.POINTER(wt.RECT)]
        user32.IsWindowVisible.argtypes = [wt.HWND]
        user32.IsWindowVisible.restype = wt.BOOL
        user32.GetWindowLongW.argtypes = [wt.HWND, ctypes.c_int]
        user32.GetWindowLongW.restype = wt.LONG
        user32.MonitorFromWindow.argtypes = [wt.HWND, wt.DWORD]
        user32.MonitorFromWindow.restype = wt.HANDLE
        user32.GetMonitorInfoW.argtypes = [wt.HANDLE, ctypes.c_void_p]
        user32.GetMonitorInfoW.restype = wt.BOOL

        class MONITORINFO(ctypes.Structure):
            _fields_ = [("cbSize", wt.DWORD), ("rcMonitor", wt.RECT),
                        ("rcWork", wt.RECT), ("dwFlags", wt.DWORD)]

        hwnd = hwnd_override or user32.FindWindowW(None, title)
        out["hwnd"] = int(hwnd) if hwnd else None
        if not hwnd:
            out["error"] = "window not found by title %r" % title
            return out
        rc = wt.RECT()
        user32.GetWindowRect(hwnd, ctypes.byref(rc))
        rect = [int(rc.left), int(rc.top), int(rc.right), int(rc.bottom)]
        out["rect"] = rect
        exp = out["expected_rect"]
        out["rect_ok"] = (rect == exp)
        out["visible"] = bool(user32.IsWindowVisible(hwnd))
        ex = int(user32.GetWindowLongW(hwnd, -20))  # GWL_EXSTYLE
        out["topmost"] = bool(ex & 0x00000008)       # WS_EX_TOPMOST

        hmon = user32.MonitorFromWindow(hwnd, 2)     # MONITOR_DEFAULTTONEAREST
        mi = MONITORINFO()
        mi.cbSize = ctypes.sizeof(MONITORINFO)
        if hmon and user32.GetMonitorInfoW(hmon, ctypes.byref(mi)):
            mrect = [int(mi.rcMonitor.left), int(mi.rcMonitor.top),
                     int(mi.rcMonitor.right), int(mi.rcMonitor.bottom)]
            out["monitor"] = mrect
            out["monitor_primary"] = bool(mi.dwFlags & 1)
            inside = (mrect[0] <= rect[0] and mrect[1] <= rect[1]
                      and rect[2] <= mrect[2] and rect[3] <= mrect[3])
            if require_monitor_exact:
                out["monitor_ok"] = bool(inside and mrect == rect)
            else:
                out["monitor_ok"] = bool(inside)
        else:
            out["error"] = "MonitorFromWindow/GetMonitorInfo failed"

        if pixel_check:
            all_ok = True
            for q in CALIB_QUADS:
                base_x = left + (0 if q["corner"] == "tl" else width - PATCH)
                base_y = top + (0 if q["corner"] == "tl" else height - PATCH)
                px = base_x + q["dx"] + QUAD // 2
                py = base_y + q["dy"] + QUAD // 2
                entry = {"corner": q["corner"], "x": int(px), "y": int(py),
                         "expected": list(q["rgb"]), "actual": None, "ok": False,
                         "error": None}
                try:
                    raw = _grab_bgra(int(px), int(py), 1, 1)
                    actual = [raw[2], raw[1], raw[0]]  # BGR -> RGB
                    entry["actual"] = actual
                    ok = all(abs(int(a) - int(e)) <= tolerance
                             for a, e in zip(actual, q["rgb"]))
                    entry["ok"] = bool(ok)
                    all_ok = all_ok and ok
                except Exception as e:  # noqa: BLE001
                    entry["error"] = "%s: %s" % (type(e).__name__, e)
                    all_ok = False
                out["pixels"].append(entry)
            out["pixel_ok"] = bool(all_ok)
        else:
            out["pixel_ok"] = True
            out["pixels"] = []
            out["pixel_check_skipped"] = True

        out["checks"] = {
            "visible": out["visible"], "rect_ok": out["rect_ok"],
            "topmost": out["topmost"], "monitor_ok": out["monitor_ok"],
            "pixel_ok": out["pixel_ok"],
        }
        out["verified"] = bool(out["visible"] and out["rect_ok"] and out["topmost"]
                               and out["monitor_ok"] and out["pixel_ok"])
        if not out["verified"] and not out["error"]:
            bad = [k for k, v in out["checks"].items() if not v]
            out["error"] = "failed checks: " + ", ".join(bad)
    except Exception as e:  # noqa: BLE001
        out["error"] = "%s: %s" % (type(e).__name__, e)
    return out


def restore_scene(title):
    """Re-assert topmost for a scene window; returns True if it was found."""
    if os.name != "nt":
        return False
    _dpi_aware()
    try:
        user32 = ctypes.windll.user32
        user32.FindWindowW.restype = wt.HWND
        user32.FindWindowW.argtypes = [wt.LPCWSTR, wt.LPCWSTR]
        hwnd = user32.FindWindowW(None, title)
        if not hwnd:
            return False
        user32.SetWindowPos.argtypes = [wt.HWND, wt.HWND, ctypes.c_int, ctypes.c_int,
                                        ctypes.c_int, ctypes.c_int, wt.UINT]
        # HWND_TOPMOST, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW
        return bool(user32.SetWindowPos(hwnd, wt.HWND(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0040))
    except Exception:
        return False


def main(argv=None):
    ap = argparse.ArgumentParser(description="Benchmark test pattern (static or dynamic)")
    ap.add_argument("--left", type=int, default=0)
    ap.add_argument("--top", type=int, default=0)
    ap.add_argument("--width", type=int, default=2560)
    ap.add_argument("--height", type=int, default=1600)
    ap.add_argument("--anim", action="store_true",
                    help="animate the pattern (otherwise draw one static frame)")
    ap.add_argument("--duration", type=float, default=0.0,
                    help="seconds before self-exit; 0 = run until killed")
    ap.add_argument("--ready-file", default=None,
                    help="JSON written once visibility verification finishes")
    ap.add_argument("--seed", type=int, default=185)
    ap.add_argument("--title", default=DEFAULT_TITLE,
                    help="window title; the runner uses a unique title per run")
    ap.add_argument("--verify-timeout", type=float, default=10.0)
    ap.add_argument("--tolerance", type=float, default=48.0)
    ap.add_argument("--require-monitor-exact", action="store_true",
                    help="the target rect must equal the monitor rect (virtual screen)")
    args = ap.parse_args(argv)
    _dpi_aware()
    import tkinter as tk

    W, H = max(64, args.width), max(64, args.height)
    root = tk.Tk()
    root.title(args.title)
    try:
        root.overrideredirect(True)
    except Exception:
        pass
    try:
        root.attributes("-topmost", True)
    except Exception:
        pass
    root.configure(bg="#000000")
    root.geometry("%dx%d+%d+%d" % (W, H, args.left, args.top))
    canvas = tk.Canvas(root, width=W, height=H, bg="#05070c", highlightthickness=0, bd=0)
    canvas.pack(fill="both", expand=True)

    rng = random.Random(args.seed)
    colours = ["#ffffff", "#e53935", "#43a047", "#1e88e5", "#fdd835",
               "#8e24aa", "#00acc1", "#fb8c00", "#d81b60", "#3949ab"]
    bars = []
    n_bars = 10
    for i in range(n_bars):
        col = colours[i % len(colours)]
        alt = colours[(i + 3) % len(colours)]
        r = canvas.create_rectangle(-10, 0, -10, H, fill=col, outline="#000000", width=0)
        bars.append({"id": r, "alt": alt, "phase": rng.random(), "i": i})
    band = canvas.create_rectangle(0, 0, W, max(8, H // 28), fill="#ffffff", outline="")
    block = canvas.create_rectangle(0, 0, max(24, W // 20), max(24, H // 20),
                                    fill="#ffeb3b", outline="#000000", width=2)
    grid = []
    for gx in range(1, 8):
        x = int(W * gx / 8)
        grid.append(canvas.create_line(x, 0, x, H, fill="#2b3644", width=1))
    for gy in range(1, 5):
        y = int(H * gy / 5)
        grid.append(canvas.create_line(0, y, W, y, fill="#2b3644", width=1))
    big = canvas.create_text(W * 0.5, H * 0.40, text="00000", fill="#ffffff",
                             font=("Consolas", max(60, int(H * 0.24)), "bold"),
                             anchor="center")
    sub = canvas.create_text(W * 0.5, H * 0.64,
                             text="DROIDEXTEND STAGE-0" + ("" if args.anim else " STATIC"),
                             fill="#b0bec5", font=("Consolas", max(14, int(H * 0.035)), "bold"),
                             anchor="center")
    stamp = canvas.create_text(W * 0.5, H * 0.72, text="frame 0", fill="#90caf9",
                               font=("Consolas", max(11, int(H * 0.025))), anchor="center")
    swatches = []
    sw = max(40, W // 24)
    for i in range(12):
        x0 = 20 + i * (sw + 8)
        y0 = H - sw - 20
        swatches.append(canvas.create_rectangle(x0, y0, x0 + sw, y0 + sw,
                                                fill=colours[i % len(colours)],
                                                outline="#000000"))
    marker = canvas.create_rectangle(0, 0, max(30, W // 40), max(30, W // 40),
                                     fill="#ff1744", outline="#ffffff", width=2)
    hb_geom = heartbeat_rect(W, H)
    hb_item = None
    if not args.anim:
        hb_item = canvas.create_rectangle(
            hb_geom["x"], hb_geom["y"], hb_geom["x1"], hb_geom["y1"],
            fill=HEARTBEAT_PALETTE[0], outline="#000000", width=1,
            tags="heartbeat")
    # Calibration patches are created last so they stay on top of bars/text.
    for q in CALIB_QUADS:
        base_x = 0 if q["corner"] == "tl" else W - PATCH
        base_y = 0 if q["corner"] == "tl" else H - PATCH
        canvas.create_rectangle(base_x + q["dx"], base_y + q["dy"],
                                base_x + q["dx"] + QUAD, base_y + q["dy"] + QUAD,
                                fill=q["color"], outline="", width=0, tags="calib")

    t0 = time.monotonic()
    state = {"frame": 0, "ready": False, "attempts": 0}

    def pulse():
        """Static-mode 1 Hz heartbeat: one small square changes colour."""
        if hb_item is None:
            return
        state["beat"] = state.get("beat", 0) + 1
        colour = HEARTBEAT_PALETTE[state["beat"] % len(HEARTBEAT_PALETTE)]
        try:
            canvas.itemconfigure(hb_item, fill=colour)
        except Exception:
            return
        if not state["ready"]:
            state["beat_colour"] = colour
        root.after(HEARTBEAT_INTERVAL_MS, pulse)

    def draw():
        elapsed = time.monotonic() - t0
        frame = int(elapsed * 60) + 1
        state["frame"] = frame
        t = elapsed if args.anim else 0.0
        bw = W / n_bars
        for b in bars:
            speed = 60.0 + 35.0 * (b["i"] + 1)
            span = W + bw
            x = ((b["phase"] * span + t * speed) % span) - bw
            canvas.coords(b["id"], x, 0, x + bw * 0.72, H)
            if args.anim and (frame // 15 + b["i"]) % 2 == 0:
                canvas.itemconfigure(b["id"], fill=b["alt"])
            elif not args.anim:
                canvas.itemconfigure(b["id"], fill=colours[b["i"] % len(colours)])
        by = (t * (H * 0.17)) % H if args.anim else H * 0.15
        bh = max(8, H // 26)
        canvas.coords(band, 0, by, W, by + bh)
        mx = (W * 0.5) + (W * 0.42) * (math.cos(t * 1.7) if args.anim else 0.6)
        my = (H * 0.5) + (H * 0.34) * (math.sin(t * 2.3) if args.anim else 0.2)
        ms = max(28, W // 32)
        canvas.coords(marker, mx - ms, my - ms, mx + ms, my + ms)
        canvas.itemconfigure(big, text="%05d" % (frame % 100000))
        canvas.itemconfigure(stamp, text="t=%07.3fs  frame=%d  %dx%d" % (elapsed, frame, W, H))
        if args.anim and frame % 6 == 0:
            ci = (frame // 6) % len(colours)
            canvas.itemconfigure(big, fill=colours[(ci + 1) % len(colours)])
            canvas.itemconfigure(swatches[ci], fill=colours[(ci + 5) % len(colours)])
        x0 = (t * (W * 0.12)) % max(1, W - ms * 3) if args.anim else W * 0.1
        canvas.coords(block, x0, H * 0.82, x0 + ms * 3, H * 0.82 + ms)
        if args.anim:
            root.after(16, draw)

    verify_deadline = time.monotonic() + max(0.5, args.verify_timeout)

    def try_verify():
        if state["ready"]:
            return
        try:
            root.update_idletasks()
        except Exception:
            pass
        state["attempts"] += 1
        res = verify_visible(args.title, args.left, args.top, W, H,
                             require_monitor_exact=args.require_monitor_exact,
                             tolerance=args.tolerance)
        res.update({
            "ok": bool(res.get("verified")), "pid": os.getpid(), "anim": bool(args.anim),
            "seed": int(args.seed), "left": int(args.left), "top": int(args.top),
            "width": int(W), "height": int(H), "attempts": state["attempts"],
            "heartbeat": (None if args.anim else dict(hb_geom, beat=state.get("beat", 0))),
            "ready_at": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
            "ready_at_epoch": time.time(),
        })
        if res.get("verified"):
            state["ready"] = True
            _write_ready(args.ready_file, res)
            try:
                root.lift()
            except Exception:
                pass
            return
        if time.monotonic() >= verify_deadline:
            state["ready"] = True
            res["error"] = res.get("error") or "visibility verification timed out"
            _write_ready(args.ready_file, res)
            return
        root.after(100, try_verify)

    root.after(150, try_verify)
    draw()
    if hb_item is not None:
        root.after(HEARTBEAT_FIRST_MS, pulse)
    if args.duration and args.duration > 0:
        root.after(int(args.duration * 1000), root.destroy)
    try:
        root.mainloop()
    except KeyboardInterrupt:
        pass
    return 0


if __name__ == "__main__":
    sys.exit(main())
