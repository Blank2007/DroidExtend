"""The window frame, in the one way Windows likes it.

The page paints everything, but the window underneath is a real window: the
system keeps its frame, its shadow and its rounded corners, and every native
gesture keeps working -- Aero Snap, Win+arrow, double click on the title bar,
Alt+Space, the taskbar menu, dragging between monitors, eight-way resizing.

How that is done:

* the WinForms window is given back WS_THICKFRAME | WS_CAPTION | WS_MAXIMIZEBOX
  | WS_MINIMIZEBOX | WS_SYSMENU, so the system believes in a frame again;
* WM_NCCALCSIZE then shrinks the client area by the border only, not by the
  title bar, so the caption is never drawn and the page fills what is left;
* the client area is inset by the real border width, which leaves the system's
  own resize band outside it -- that is why resizing, snapping and the shadow
  behave exactly like they do for every other window;
* dragging and double clicking come from the page: it asks for WM_NCLBUTTONDOWN
  with HTCAPTION, and from there Windows itself runs the drag loop (snap
  previews included).

Coordinates are physical pixels; the caller passes the DPI scale of the window.
"""
import ctypes
import ctypes.wintypes as wt
import threading
import time

import os as _os

_TRACE = _os.environ.get("DX_TRACE") or None

_u32 = ctypes.WinDLL("user32", use_last_error=True)
_gdi = ctypes.WinDLL("gdi32")
try:
    import caption as _caption
except Exception:            # pragma: no cover - the shell runs without it
    _caption = None
_dwm = ctypes.WinDLL("dwmapi")
_shcore = ctypes.WinDLL("shcore")

LRESULT = ctypes.c_ssize_t
WNDPROC = ctypes.WINFUNCTYPE(LRESULT, wt.HWND, ctypes.c_uint, ctypes.c_size_t,
                             ctypes.c_ssize_t)

GWL_STYLE = -16
GWL_EXSTYLE = -20
WS_POPUP = 0x80000000
WS_THICKFRAME = 0x00040000
WS_CAPTION = 0x00C00000
WS_SYSMENU = 0x00080000
WS_MINIMIZEBOX = 0x00020000
WS_MAXIMIZEBOX = 0x00010000
WS_CLIPCHILDREN = 0x02000000

WM_GETMINMAXINFO = 0x0024
WM_NCCALCSIZE = 0x0083
WM_NCHITTEST = 0x0084
WM_NCLBUTTONDOWN = 0x00A1
WM_NCLBUTTONDBLCLK = 0x00A3
WM_NCRBUTTONDOWN = 0x00A4
WM_NCRBUTTONUP = 0x00A5
WM_NCRBUTTONDBLCLK = 0x00A6
WM_SYSCOMMAND = 0x0112
WM_PAINT = 0x000F
WM_SIZE = 0x0005
WM_DPICHANGED = 0x02E0
WM_SETTINGCHANGE = 0x001A
WM_QUERYENDSESSION = 0x0011
WM_ENDSESSION = 0x0016

HTCAPTION = 2
HTCLIENT = 1
GWL_WNDPROC = -4
SWP_NOSIZE = 0x0001
SWP_NOMOVE = 0x0002
SWP_NOZORDER = 0x0004
SWP_NOACTIVATE = 0x0010
SWP_SHOWWINDOW = 0x0040
SWP_FRAMECHANGED = 0x0020
SW_HIDE = 0
SW_SHOW = 5
SW_MAXIMIZE = 3
SW_MINIMIZE = 6
SW_RESTORE = 9
SM_CXSIZEFRAME = 32
SM_CYSIZEFRAME = 33
SM_CXPADDEDBORDER = 92
MONITOR_DEFAULTTONEAREST = 2
DWMWA_TRANSITIONS_FORCEDISABLED = 3
DWMWA_WINDOW_CORNER_PREFERENCE = 33
DWMWCP_ROUND = 2
DWMWCP_DONOTROUND = 1
DWMWA_BORDER_COLOR = 34
DWMWA_CAPTION_COLOR = 35
DWMWA_USE_IMMERSIVE_DARK_MODE = 20
DWMWA_USE_IMMERSIVE_DARK_MODE_OLD = 19

# The page's own palette (web/style.css): the frame DWM draws must match it,
# otherwise the eight pixels above the client area show up in the accent colour.
FRAME_BG_DARK = 0x0E0F12
FRAME_BG_LIGHT = 0xF5F7FA
FRAME_LINE_DARK = 0x26282C
FRAME_LINE_LIGHT = 0xE7E9ED

VK_LBUTTON = 0x01
VK_ESCAPE = 0x1B
MIN_W = 880
MIN_H = 600
CAPTION_H = 44        # the page's title bar, in CSS pixels
BUTTONS_W = 140       # the window buttons on its right, in CSS pixels
ENUMPROC = ctypes.WINFUNCTYPE(ctypes.c_bool, wt.HWND, ctypes.c_size_t)
RGN_DIFF = 4


class RECT(ctypes.Structure):
    _fields_ = [("left", ctypes.c_long), ("top", ctypes.c_long),
                ("right", ctypes.c_long), ("bottom", ctypes.c_long)]


class NCCALCSIZE_PARAMS(ctypes.Structure):
    _fields_ = [("rgrc", RECT * 3), ("lppos", ctypes.c_void_p)]


class MINMAXINFO(ctypes.Structure):
    _fields_ = [("ptReserved", wt.POINT), ("ptMaxSize", wt.POINT),
                ("ptMaxPosition", wt.POINT), ("ptMinTrackSize", wt.POINT),
                ("ptMaxTrackSize", wt.POINT)]


class WINDOWPLACEMENT(ctypes.Structure):
    _fields_ = [("length", ctypes.c_uint), ("flags", ctypes.c_uint),
                ("showCmd", ctypes.c_uint), ("ptMinPosition", wt.POINT),
                ("ptMaxPosition", wt.POINT), ("rcNormalPosition", RECT)]


class MONITORINFO(ctypes.Structure):
    _fields_ = [("cbSize", wt.DWORD), ("rcMonitor", RECT),
                ("rcWork", RECT), ("dwFlags", wt.DWORD)]


_gdi.CreateRectRgn.restype = wt.HRGN
_gdi.CreateRectRgn.argtypes = [ctypes.c_int] * 4
_gdi.CombineRgn.restype = ctypes.c_int
_gdi.CombineRgn.argtypes = [wt.HRGN, wt.HRGN, wt.HRGN, ctypes.c_int]
_u32.SetWindowRgn.restype = ctypes.c_int
_u32.SetWindowRgn.argtypes = [wt.HWND, wt.HRGN, wt.BOOL]
_u32.GetWindowLongPtrW.restype = ctypes.c_ssize_t
_u32.SetWindowLongPtrW.restype = ctypes.c_ssize_t
_u32.SetWindowLongPtrW.argtypes = [wt.HWND, ctypes.c_int, ctypes.c_ssize_t]
_u32.DefWindowProcW.restype = LRESULT
_u32.DefWindowProcW.argtypes = [wt.HWND, ctypes.c_uint, ctypes.c_size_t,
                                ctypes.c_ssize_t]
_u32.SendMessageW.restype = LRESULT
_u32.SendMessageW.argtypes = [wt.HWND, ctypes.c_uint, ctypes.c_size_t,
                              ctypes.c_ssize_t]
_u32.CallWindowProcW.restype = LRESULT
_u32.CallWindowProcW.argtypes = [ctypes.c_void_p, wt.HWND, ctypes.c_uint,
                                 ctypes.c_size_t, ctypes.c_ssize_t]
SC_SIZE = 0xF000
SC_MOVE = 0xF010
SC_MINIMIZE = 0xF020
SC_MAXIMIZE = 0xF030
SC_CLOSE = 0xF060
SC_RESTORE = 0xF120
MF_GRAYED = 0x00000001
TPM_RETURNCMD = 0x0100
_u32.GetSystemMenu.restype = wt.HMENU
_u32.GetSystemMenu.argtypes = [wt.HWND, wt.BOOL]
_u32.EnableMenuItem.restype = ctypes.c_int
_u32.EnableMenuItem.argtypes = [wt.HMENU, ctypes.c_uint, ctypes.c_uint]
_u32.TrackPopupMenu.restype = ctypes.c_int
_u32.TrackPopupMenu.argtypes = [wt.HMENU, ctypes.c_uint, ctypes.c_int,
                                ctypes.c_int, ctypes.c_int, wt.HWND,
                                ctypes.c_void_p]
_u32.GetWindowRect.argtypes = [wt.HWND, ctypes.POINTER(RECT)]
_u32.SetWindowPos.argtypes = [wt.HWND, wt.HWND, ctypes.c_int, ctypes.c_int,
                              ctypes.c_int, ctypes.c_int, ctypes.c_uint]
_u32.SetWindowPos.restype = ctypes.c_bool
_u32.ShowWindow.argtypes = [wt.HWND, ctypes.c_int]
_u32.ShowWindow.restype = ctypes.c_bool
_u32.IsZoomed.argtypes = [wt.HWND]
_u32.IsZoomed.restype = ctypes.c_bool
_u32.IsIconic.argtypes = [wt.HWND]
_u32.IsIconic.restype = ctypes.c_bool
_u32.GetDpiForWindow.argtypes = [wt.HWND]
_u32.GetDpiForWindow.restype = ctypes.c_uint
_u32.GetSystemMetricsForDpi.argtypes = [ctypes.c_int, ctypes.c_uint]
_u32.GetSystemMetricsForDpi.restype = ctypes.c_int
_u32.MonitorFromWindow.argtypes = [wt.HWND, ctypes.c_uint]
_u32.MonitorFromWindow.restype = ctypes.c_void_p
_u32.MonitorFromPoint.argtypes = [wt.POINT, ctypes.c_uint]
_u32.MonitorFromPoint.restype = ctypes.c_void_p
_u32.GetMonitorInfoW.argtypes = [ctypes.c_void_p, ctypes.POINTER(MONITORINFO)]
_u32.PostMessageW.argtypes = [wt.HWND, ctypes.c_uint, ctypes.c_size_t,
                              ctypes.c_ssize_t]
_u32.SendMessageW.restype = LRESULT
_u32.SendMessageW.argtypes = [wt.HWND, ctypes.c_uint, ctypes.c_size_t,
                              ctypes.c_ssize_t]
_u32.ReleaseCapture.argtypes = []
_u32.ReleaseCapture.restype = ctypes.c_bool
_u32.SetForegroundWindow.argtypes = [wt.HWND]
_u32.SetForegroundWindow.restype = ctypes.c_bool
_u32.GetWindowTextLengthW.argtypes = [wt.HWND]
_u32.GetWindowTextW.argtypes = [wt.HWND, ctypes.c_wchar_p, ctypes.c_int]
_u32.GetWindowThreadProcessId.argtypes = [wt.HWND, ctypes.POINTER(ctypes.c_ulong)]
_u32.EnumWindows.argtypes = [ctypes.c_void_p, ctypes.c_size_t]
_u32.EnumChildWindows.argtypes = [wt.HWND, ctypes.c_void_p, ctypes.c_size_t]
_u32.EnumChildWindows.restype = ctypes.c_bool
_u32.GetClassNameW.argtypes = [wt.HWND, ctypes.c_wchar_p, ctypes.c_int]
_u32.GetClassNameW.restype = ctypes.c_int


def _set_long(hwnd, index, value):
    try:
        return _u32.SetWindowLongPtrW(hwnd, index, value)
    except AttributeError:                                            # 32 bit
        return _u32.SetWindowLongW(hwnd, index, value)


def _get_long(hwnd, index):
    try:
        return _u32.GetWindowLongPtrW(hwnd, index)
    except AttributeError:                                            # 32 bit
        return _u32.GetWindowLongW(hwnd, index)


def dpi_aware():
    """Physical pixels everywhere -- must run before the first window exists."""
    try:
        _shcore.SetProcessDpiAwareness(2)
    except Exception:
        try:
            _u32.SetProcessDPIAware()
        except Exception:
            pass


def find_hwnd(title, pid):
    """The top level window of this process whose caption is exactly title."""
    found = []

    def _enum(h, _lp):
        n = _u32.GetWindowTextLengthW(h)
        if not n:
            return True
        buf = ctypes.create_unicode_buffer(n + 1)
        _u32.GetWindowTextW(h, buf, n + 1)
        p = ctypes.c_ulong()
        _u32.GetWindowThreadProcessId(h, ctypes.byref(p))
        if p.value == pid and buf.value == title:
            found.append(h)
        return True

    _u32.EnumWindows(ENUMPROC(_enum), 0)
    return found[0] if found else 0


def _env_no(name):
    import os
    return str(os.environ.get(name, "")).strip() not in ("", "0", "no", "false")


def _class_name(hwnd):
    buf = ctypes.create_unicode_buffer(256)
    _u32.GetClassNameW(wt.HWND(hwnd), buf, 256)
    return buf.value


def _monitor_info(handle):
    info = MONITORINFO()
    info.cbSize = ctypes.sizeof(MONITORINFO)
    if handle and _u32.GetMonitorInfoW(handle, ctypes.byref(info)):
        return info
    return None


def work_area(x, y):
    """(left, top, right, bottom) of the monitor nearest a point."""
    info = _monitor_info(_u32.MonitorFromPoint(wt.POINT(int(x), int(y)),
                                               MONITOR_DEFAULTTONEAREST))
    if info is None:
        return (0, 0, 2560, 1540)
    w = info.rcWork
    return (w.left, w.top, w.right, w.bottom)


# ------------------------------------------------------------------ one copy
# Starting the program twice is a real mistake here: the second copy creates its
# own window, its own tray icon and its own session, and the first one keeps the
# virtual screen.  A named mutex is the cheapest way to find out, and the copy
# that comes second just raises the window of the first and leaves.
ERROR_ALREADY_EXISTS = 183
MUTEX_NAME = "Local\\DroidExtend.SingleInstance"
_mutex = None


def single_instance():
    """True for the first copy.  The handle lives in this module for the run."""
    global _mutex
    try:
        k32 = ctypes.WinDLL("kernel32", use_last_error=True)
        k32.CreateMutexW.restype = wt.HANDLE
        k32.CreateMutexW.argtypes = [ctypes.c_void_p, wt.BOOL, wt.LPCWSTR]
        _mutex = k32.CreateMutexW(None, False, MUTEX_NAME)
        return ctypes.get_last_error() != ERROR_ALREADY_EXISTS
    except Exception:
        return True


def activate_existing(title):
    """Show and raise the window of the copy that is already running."""
    found = []
    proc = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)

    def cb(h, l):
        n = _u32.GetWindowTextLengthW(h)
        if n:
            buf = ctypes.create_unicode_buffer(n + 1)
            _u32.GetWindowTextW(h, buf, n + 1)
            if buf.value == title:
                r = RECT()
                _u32.GetWindowRect(h, ctypes.byref(r))
                if (r.right - r.left) > 200 and (r.bottom - r.top) > 200:
                    found.append(h)
        return True

    try:
        _u32.EnumWindows(proc(cb), 0)
    except Exception:
        return False
    if not found:
        return False
    h = wt.HWND(found[0])
    # SW_RESTORE also brings back a window that is hidden in the tray.
    _u32.ShowWindow(h, SW_RESTORE)
    _u32.SetWindowPos(h, wt.HWND(-1), 0, 0, 0, 0,
                      SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW)
    _u32.SetWindowPos(h, wt.HWND(-2), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE)
    _u32.SetForegroundWindow(h)
    return True


class Win(object):
    """One real window, wearing the page as its client area."""

    def __init__(self, hwnd, scale=1.0, on_state=None, native_caption=False):
        self.hwnd = wt.HWND(hwnd)
        # With a real caption the shell draws and owns the title bar; the
        # page then starts below it and nothing in this class has to
        # imitate a window frame at all.
        self.native_caption = bool(native_caption)
        self.scale = float(scale or 1.0)
        self.on_state = on_state
        self.maxed = bool(_u32.IsZoomed(self.hwnd))
        self.min_w = int(MIN_W * self.scale)
        self.min_h = int(MIN_H * self.scale)
        self._proc = WNDPROC(self._wndproc)
        self._old = None
        # Child windows of the page, and the procedure they had before we
        # taught them what a caption is (see hook_caption).
        self._caps = {}
        self._cap_proc = WNDPROC(self._cap_wndproc)
        # When the page's title bar is a band of this window itself (not part of
        # the WebView), the hit test below is what makes Windows treat it as a
        # caption -- and that is what puts the shell's own move loop in charge.
        self._native_band = False
        # The window the page paints through, and the region already cut
        # out of it (see cut_caption_hole).
        self._page = None
        self._hole = None
        # The band the page no longer paints (see cut_caption_hole) is painted
        # here instead, so the caption keeps looking like the page's own.
        self.caption = (_caption.Caption(self.scale, True)
                        if _caption is not None else None)
        self._cap_dirty = True
        self._lock = threading.Lock()
        self._stop = False
        self._normal = self.rect()
        self._before = self._normal
        self._dragging = False
        # Called on a side thread when the machine asks to shut down (see
        # _shutdown_hook); the shell sets it, because the shell owns the session.
        self.on_shutdown = None
        self._shutdown_busy = False
        self._iconic = bool(_u32.IsIconic(self.hwnd))
        self.dpi = _u32.GetDpiForWindow(self.hwnd) or 96
        self.border = self._border_width()
        self._fix_style()
        self._hook()
        self._dwm()
        # The style landed before the hook did, so the very first non-client
        # calculation still went through the old procedure and left room for a
        # caption. Ask for one more frame change now that we answer the message.
        self._reframe()
        if not _env_no("DX_NO_WATCH"):
            threading.Thread(target=self._watch, name="dx-frame",
                             daemon=True).start()

    # ------------------------------------------------------------- the frame
    def _border_width(self):
        x = _u32.GetSystemMetricsForDpi(SM_CXSIZEFRAME, self.dpi)
        px = _u32.GetSystemMetricsForDpi(SM_CXPADDEDBORDER, self.dpi)
        return max(1, x + px)

    def _fix_style(self):
        style = int(_get_long(self.hwnd, GWL_STYLE))
        want = (WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX |
                WS_MAXIMIZEBOX | WS_CLIPCHILDREN)
        style = (style | want) & ~int(WS_POPUP)
        _set_long(self.hwnd, GWL_STYLE, ctypes.c_ssize_t(style).value)
        _u32.SetWindowPos(self.hwnd, None, 0, 0, 0, 0,
                          SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER |
                          SWP_NOACTIVATE | SWP_FRAMECHANGED)

    def _hook(self):
        old = _set_long(self.hwnd, -4, ctypes.cast(self._proc, ctypes.c_void_p).value)
        self._old = old or None

    def _reframe(self):
        _u32.SetWindowPos(self.hwnd, None, 0, 0, 0, 0,
                          SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER |
                          SWP_NOACTIVATE | SWP_FRAMECHANGED)

    def _dwm(self):
        """Rounded corners, from DWM."""
        round_pref = ctypes.c_int(DWMWCP_ROUND)
        _dwm.DwmSetWindowAttribute(self.hwnd, DWMWA_WINDOW_CORNER_PREFERENCE,
                                   ctypes.byref(round_pref),
                                   ctypes.sizeof(round_pref))
        # Deliberately NOT DWMWA_TRANSITIONS_FORCEDISABLED: it was set to hide
        # the old start-up jump, but it also removes the shell's minimise and
        # restore animations, and users notice that the window no longer
        # shrinks into the taskbar the way every other window does.  The jump
        # itself is fixed where it belongs -- in after_start(), by showing the
        # window through our own ShowWindow instead of pywebview's.

    def dark_frame(self, dark=True):
        v = ctypes.c_int(1 if dark else 0)
        for attr in (DWMWA_USE_IMMERSIVE_DARK_MODE,
                     DWMWA_USE_IMMERSIVE_DARK_MODE_OLD):
            _dwm.DwmSetWindowAttribute(self.hwnd, attr, ctypes.byref(v), 4)

    @staticmethod
    def _colorref(rgb):
        if rgb is None:
            return 0xFFFFFFFF           # DWMWA_COLOR_DEFAULT
        r = (rgb >> 16) & 0xFF
        g = (rgb >> 8) & 0xFF
        b = rgb & 0xFF
        return (b << 16) | (g << 8) | r       # COLORREF is 0x00BBGGRR

    def _set_color(self, attr, rgb):
        c = ctypes.c_uint(self._colorref(rgb))
        try:
            return _dwm.DwmSetWindowAttribute(self.hwnd, attr,
                                              ctypes.byref(c), ctypes.sizeof(c))
        except Exception:
            return -1

    def border_color(self, rgb):
        """The outer 1 px hair line around the window, in 0xRRGGBB."""
        return self._set_color(DWMWA_BORDER_COLOR, rgb)

    def frame_colors(self, bg, border=None):
        """Paint the frame DWM owns in the page's own colours.

        Measured on 26100: the eight pixels above the client area take their
        colour from DWMWA_CAPTION_COLOR -- left, right and bottom already show
        the page background -- so a dark window with the default caption gets a
        bright blue strip along its top edge.  Setting the caption colour to the
        page background makes the frame disappear into the page while every
        pixel of it stays a real, resizable system border.
        """
        self._set_color(DWMWA_CAPTION_COLOR, bg)
        self._set_color(DWMWA_BORDER_COLOR, border)

    def round_corners(self):
        """Kept for callers: DWM owns the corners now, nothing to clip."""
        self._dwm()

    def _wndproc(self, hwnd, msg, wparam, lparam):
        if _TRACE:
            try:
                with open(_TRACE, "a") as f:
                    f.write("%04x %d %d\n" % (msg, wparam, lparam))
            except Exception:
                pass
        try:
            if msg == WM_NCCALCSIZE and wparam and not self.native_caption:
                self._calc_client(lparam)
                return 0
            if msg == WM_GETMINMAXINFO:
                self._minmax(lparam)
                return 0
            if msg == WM_QUERYENDSESSION:
                # Answer TRUE ourselves.  DefWindowProc does that too, but the
                # toolkit's own procedure behind it answers FALSE (measured
                # 2026-11-30: SendMessage gave 0), and a FALSE here does not
                # just delay the shutdown -- Windows asks the person whether to
                # force it.  This is only the chance to clean up first.
                self._shutdown_hook()
                return 1
            if msg == WM_ENDSESSION:
                return 0
            if msg == WM_NCHITTEST and self._native_band:
                if self._in_caption(lparam):
                    return HTCAPTION
            if msg == WM_NCRBUTTONUP and wparam == HTCAPTION:
                if self._system_menu(lparam):
                    return 0
            if msg in (WM_NCLBUTTONDOWN, WM_NCLBUTTONDBLCLK,
                       WM_NCRBUTTONDBLCLK) and wparam == HTCAPTION:
                # Straight to DefWindowProc: the toolkit's own procedure treats a
                # borderless form as having no caption and ignores this, but the
                # default one starts the system drag loop (snap previews and all).
                return _u32.DefWindowProcW(hwnd, msg, wparam, lparam)
        except Exception as _e:
            if _TRACE:
                try:
                    with open(_TRACE, "a") as f:
                        f.write("wndproc-err %04x %r" % (msg, _e) + chr(10))
                except Exception:
                    pass
        r = _u32.CallWindowProcW(self._old, hwnd, msg, wparam, lparam)
        if msg == WM_PAINT and self.caption is not None:
            try:
                self._paint_caption()
            except Exception:
                pass
        return r

    def _shutdown_hook(self):
        """Let go of the virtual screen while Windows is going down.

        WM_QUERYENDSESSION is the last moment an application gets to put its
        house in order before the machine stops.  Skipping it is what left a
        virtual screen attached to the desktop and the driver enabled across a
        reboot -- the computer then came back stuck in extend mode onto a
        screen nothing was streaming to (issue #6).

        Everything happens on a side thread, because a window procedure has to
        answer quickly: Windows waits a few seconds, then stops waiting.  Two
        seconds is the budget.  Within it pnputil finishes the part that
        decides whether the screen is there after the reboot (measured
        0.03 s); the start-up clean-up in core is the belt to these braces.
        """
        if self._shutdown_busy or self.on_shutdown is None:
            return
        self._shutdown_busy = True
        done = threading.Event()

        def work():
            try:
                self.on_shutdown()
            except Exception:
                pass
            finally:
                done.set()

        threading.Thread(target=work, name="dx-shutdown", daemon=True).start()
        done.wait(2.0)

    def _system_menu(self, lparam):
        """The window's own system menu, at the point of the right click.

        The menu itself, and every command on it, belong to Windows; only the
        call is ours, because the toolkit's borderless form has no caption to
        bring it up on its own.
        """
        if _TRACE:
            try:
                with open(_TRACE, "a") as f:
                    f.write("menu-enter %r %r" % (lparam, self.hwnd) + chr(10))
            except Exception:
                pass
        raw = self.hwnd
        h = wt.HWND(raw if isinstance(raw, int) else (raw.value or 0))
        hmenu = _u32.GetSystemMenu(h, False)
        if not hmenu:
            return False
        x = ctypes.c_short(lparam & 0xFFFF).value
        y = ctypes.c_short((lparam >> 16) & 0xFFFF).value
        zoomed = bool(_u32.IsZoomed(h))
        for cmd, on in ((SC_RESTORE, zoomed), (SC_MAXIMIZE, not zoomed),
                        (SC_MOVE, not zoomed), (SC_SIZE, not zoomed),
                        (SC_MINIMIZE, True), (SC_CLOSE, True)):
            _u32.EnableMenuItem(hmenu, cmd, 0 if on else MF_GRAYED)
        ok = _u32.SetForegroundWindow(h)
        if _TRACE:
            try:
                with open(_TRACE, "a") as f:
                    f.write("menu hmenu=%s at %d,%d fg=%s selfg=%s zoomed=%s"
                            % (hmenu, x, y, _u32.GetForegroundWindow(), ok, zoomed))
            except Exception:
                pass
        cmd = _u32.TrackPopupMenu(hmenu, TPM_RETURNCMD, x, y, 0, h, None)
        if _TRACE:
            try:
                with open(_TRACE, "a") as f:
                    f.write("menu cmd=%s last=%s" % (cmd, ctypes.GetLastError()))
            except Exception:
                pass
        if cmd:
            _u32.PostMessageW(h, WM_SYSCOMMAND, cmd, 0)
        return True

    def _page_host(self):
        """The window the page paints through, while it lives."""
        h = self._page
        if h:
            try:
                if _u32.IsWindow(wt.HWND(h)) and _class_name(h).startswith("Chrome_WidgetWin_0"):
                    return wt.HWND(h)
            except Exception:
                pass
        self._page = None
        kids = []
        try:
            def _cb(child, _lp):
                kids.append(child)
                return True
            _u32.EnumChildWindows(self.hwnd, ENUMPROC(_cb), 0)
        except Exception:
            return None
        for child in kids:
            try:
                if _class_name(child).startswith("Chrome_WidgetWin_0"):
                    self._page = int(child)
                    return wt.HWND(self._page)
            except Exception:
                continue
        return None

    # ------------------------------------------------------- the caption band
    def set_caption(self, title=None, sub=None, ver=None):
        """The words this process paints in the band, where the page used to."""
        if self.caption is None:
            return
        self.caption.set_text(title, sub, ver)
        self.repaint_caption()

    def set_caption_theme(self, dark):
        if self.caption is None:
            return
        self.caption.set_theme(dark)
        self.repaint_caption()

    def repaint_caption(self):
        if self.caption is None:
            return
        rc = RECT()
        if not _u32.GetClientRect(self.hwnd, ctypes.byref(rc)):
            return
        w = rc.right - rc.left - int(round(BUTTONS_W * self.scale))
        if w <= 0:
            return
        band = RECT(0, 0, w, int(round(CAPTION_H * self.scale)))
        self._cap_dirty = True
        _u32.InvalidateRect(self.hwnd, ctypes.byref(band), False)

    def _paint_caption(self):
        if self.caption is None:
            return
        rc = RECT()
        if not _u32.GetClientRect(self.hwnd, ctypes.byref(rc)):
            return
        w = rc.right - rc.left - int(round(BUTTONS_W * self.scale))
        if w <= 0:
            return
        self.caption.paint(self.hwnd, w)
        self._cap_dirty = False

    def cut_caption_hole(self):
        """Let the pointer reach this window through the page's title bar.

        A window region decides where a window can be hit, and a composited
        WebView keeps painting its whole surface -- so the page still draws the
        title bar, while a click in that band lands here instead of in the page.
        This window answers HTCAPTION there (see _cap_wndproc), which hands the
        drag to the shell: its move loop, its snap previews, its double click,
        its system menu, its per-monitor DPI.  Nothing about the gesture is
        decided here.  The right end of the band is left in the page, because
        those are the page's own window buttons.
        """
        target = self._page_host()
        if not target:
            return False
        rc = RECT()
        if not _u32.GetWindowRect(target, ctypes.byref(rc)):
            return False
        w, h = rc.right - rc.left, rc.bottom - rc.top
        cap = min(int(round(CAPTION_H * self.scale)), h)
        btns = min(int(round(BUTTONS_W * self.scale)), w)
        if w <= btns or cap <= 0:
            return False
        key = (w, h, cap, btns)
        if key == self._hole:
            return True
        try:
            whole = _gdi.CreateRectRgn(0, 0, w, h)
            hole = _gdi.CreateRectRgn(0, 0, w - btns, cap)
            rgn = _gdi.CreateRectRgn(0, 0, 1, 1)
            _gdi.CombineRgn(rgn, whole, hole, RGN_DIFF)
            _u32.SetWindowRgn(target, rgn, True)
        except Exception:
            return False
        self._hole = key
        self._cap_dirty = True
        return True

    def hook_caption(self):
        """Report the band the page draws its title bar in as a real caption.

        The pointer never lands on this wrapper: the page lives in a WebView
        child window, and that is the window Windows asks "caption or client?"
        when a button goes down.  Answering HTCAPTION there is what hands the
        drag to the shell -- its own move loop, with its own snap previews, its
        own monitor hopping and its own per-monitor DPI change.  Nothing about
        the gesture is decided here, which is the point: a drag that this code
        imitates is never quite the same as the one the shell performs.
        """
        kids = []
        try:
            def _cb(h, _lp):
                kids.append(h)
                return True
            _u32.EnumChildWindows(self.hwnd, ENUMPROC(_cb), 0)
        except Exception:
            return
        mine = _os.getpid()
        for h in kids:
            if int(h) in self._caps:
                continue
            # Only this process's own windows can be subclassed; the WebView's
            # render window belongs to the browser process and refuses (error 5).
            p = wt.DWORD()
            _u32.GetWindowThreadProcessId(h, ctypes.byref(p))
            if p.value != mine:
                continue
            try:
                old = _set_long(h, GWL_WNDPROC,
                                ctypes.cast(self._cap_proc,
                                            ctypes.c_void_p).value)
            except Exception:
                continue
            if old:
                self._caps[int(h)] = old
        self.cut_caption_hole()

    def _cap_wndproc(self, hwnd, msg, wparam, lparam):
        """Hit test the page's title bar as a caption for the shell's drag."""
        try:
            if msg == WM_NCHITTEST and self._in_caption(lparam):
                return HTCAPTION
            if msg in (WM_NCLBUTTONDOWN, WM_NCLBUTTONDBLCLK, WM_NCRBUTTONUP,
                       WM_NCRBUTTONDBLCLK) and wparam == HTCAPTION:
                # Post, not send: the shell answers this by running its move
                # loop, and that must happen on the window's own thread.
                _u32.PostMessageW(self.hwnd, msg, wparam, lparam)
                return 0
        except Exception:
            pass
        old = self._caps.get(int(hwnd))
        if old:
            return _u32.CallWindowProcW(ctypes.c_void_p(old), hwnd, msg,
                                        wparam, lparam)
        return _u32.DefWindowProcW(hwnd, msg, wparam, lparam)

    def _in_caption(self, lparam):
        """Is this screen point on the band the page draws as its title bar?"""
        sx = ctypes.c_short(lparam & 0xFFFF).value
        sy = ctypes.c_short((lparam >> 16) & 0xFFFF).value
        x, y, w, _h = self.rect()
        cap = int(round(CAPTION_H * self.scale))
        btns = int(round(BUTTONS_W * self.scale))
        return (y <= sy < y + cap) and (sx - x) < (w - btns)

    def _calc_client(self, lparam):
        """The client area is the whole window minus the resize border: no caption."""
        params = ctypes.cast(ctypes.c_void_p(lparam),
                             ctypes.POINTER(NCCALCSIZE_PARAMS)).contents
        r = params.rgrc[0]
        b = self.border
        # A maximized window is placed at work area minus the border on every
        # side, so the same inset lands exactly on the work area.
        r.left += b
        r.top += b
        r.right -= b
        r.bottom -= b
        params.rgrc[0] = r

    def _minmax(self, lparam):
        mmi = ctypes.cast(ctypes.c_void_p(lparam),
                          ctypes.POINTER(MINMAXINFO)).contents
        mmi.ptMinTrackSize.x = self.min_w
        mmi.ptMinTrackSize.y = self.min_h
        info = _monitor_info(_u32.MonitorFromWindow(self.hwnd,
                                                    MONITOR_DEFAULTTONEAREST))
        if info is None:
            return
        wa, mon = info.rcWork, info.rcMonitor
        b = self.border
        mmi.ptMaxPosition.x = wa.left - mon.left - b
        mmi.ptMaxPosition.y = wa.top - mon.top - b
        mmi.ptMaxSize.x = (wa.right - wa.left) + 2 * b
        mmi.ptMaxSize.y = (wa.bottom - wa.top) + 2 * b

    # ------------------------------------------------------------ the state
    def _watch(self):
        """Follow the system's state, and keep its remembered size honest."""
        last = self.maxed
        while not self._stop:
            try:
                zoomed = bool(_u32.IsZoomed(self.hwnd))
                iconic = bool(_u32.IsIconic(self.hwnd))
                visible = bool(_u32.IsWindowVisible(self.hwnd))
            except Exception:
                return
            came_back = (self._iconic and not iconic) or (last and not zoomed)
            if came_back and self._normal:
                x, y, w, h = self.rect()
                nx, ny, nw, nh = self._normal
                if abs(nw - w) > 4 or abs(nh - h) > 4:
                    self.set_rect(nx, ny, nw, nh)
            if (not zoomed and not iconic and visible and not came_back
                    and zoomed == last):
                # A settled, visible window: this is the size to come back to.
                # Not while a drag is in progress -- SetWindowPlacement in the
                # middle of a move fights the pointer.
                self._normal = self.rect()
                if not self._dragging:
                    self.sync_placement()
            self._iconic = iconic
            if zoomed != last:
                last = zoomed
                self.maxed = zoomed
                cb = self.on_state
                if cb is not None:
                    try:
                        cb(zoomed)
                    except Exception:
                        pass
            self.cut_caption_hole()
            if self.caption is not None and self._cap_dirty:
                try:
                    self.repaint_caption()
                except Exception:
                    self._cap_dirty = False
            self._ticks = getattr(self, "_ticks", 0) + 1
            if self._ticks % 24 == 0:          # every six seconds
                self.hook_caption()
            threading.Event().wait(0.25)

    # ----------------------------------------------------------------- basics
    def rect(self):
        r = RECT()
        _u32.GetWindowRect(self.hwnd, ctypes.byref(r))
        return (r.left, r.top, r.right - r.left, r.bottom - r.top)

    def client_rect(self):
        x, y, w, h = self.rect()
        b = self.border
        return (x + b, y + b, max(1, w - 2 * b), max(1, h - 2 * b))

    def set_rect(self, x, y, w, h):
        """Move and/or resize.  A None x or y keeps the window where it is."""
        flags = SWP_NOZORDER | SWP_NOACTIVATE
        if x is None or y is None:
            flags |= SWP_NOMOVE
            x = y = 0
        _u32.SetWindowPos(self.hwnd, None, int(x), int(y), int(w), int(h), flags)
        self.sync_placement()

    def sync_placement(self):
        """Teach Windows the rectangle it should come back to.

        Without this it restores to the size it computed before our frame code
        existed, which is 18 px narrower and 3 px shorter every trip through the
        taskbar or the maximize button.

        rcNormalPosition is in *screen* coordinates -- WINDOWPLACEMENT says so,
        and it is applied as-is.  Subtracting the monitor origin from it used to
        teleport the window the moment it reached a display whose origin is not
        0,0: with the virtual screen to the right of the desktop, dragging the
        window onto it put x-2560 in the placement and Windows moved the window
        back to x=140 on the primary monitor.  That is why the window could not
        be dragged onto the virtual screen at all.
        """
        if self.is_zoomed() or self.is_minimized():
            return
        wp = WINDOWPLACEMENT()
        wp.length = ctypes.sizeof(WINDOWPLACEMENT)
        if not _u32.GetWindowPlacement(self.hwnd, ctypes.byref(wp)):
            return
        x, y, w, h = self.rect()
        wp.showCmd = 1                      # SW_SHOWNORMAL
        wp.rcNormalPosition = RECT(int(x), int(y), int(x + w), int(y + h))
        _u32.SetWindowPlacement(self.hwnd, ctypes.byref(wp))
        # SetWindowPlacement may decide a window that is off the work area has to
        # come back; put it where the user put it instead.
        nx, ny, nw, nh = self.rect()
        if (nx, ny) != (x, y) or (nw, nh) != (w, h):
            _u32.SetWindowPos(self.hwnd, None, int(x), int(y), int(w), int(h),
                              SWP_NOZORDER | SWP_NOACTIVATE)

    def is_zoomed(self):
        return bool(_u32.IsZoomed(self.hwnd))

    def is_minimized(self):
        return bool(_u32.IsIconic(self.hwnd))

    # ------------------------------------------------------ window commands
    def maximize(self):
        _u32.ShowWindow(self.hwnd, SW_MAXIMIZE)

    def restore(self):
        _u32.ShowWindow(self.hwnd, SW_RESTORE)

    def toggle_max(self):
        if self.is_zoomed():
            self.restore()
        else:
            self.maximize()

    def minimize(self):
        _u32.ShowWindow(self.hwnd, SW_MINIMIZE)

    def restore_from_taskbar(self):
        _u32.PostMessageW(self.hwnd, WM_SYSCOMMAND, 0xF120, 0)

    def hide(self):
        """Take the window off the screen and off the taskbar (tray mode)."""
        _u32.ShowWindow(self.hwnd, SW_HIDE)

    def show(self):
        _u32.ShowWindow(self.hwnd, SW_SHOW)
        _u32.SetForegroundWindow(self.hwnd)
        _u32.SetWindowPos(self.hwnd, wt.HWND(-1), 0, 0, 0, 0,
                          SWP_NOMOVE | SWP_NOSIZE)

    def browse(self):
        """Let Windows run its own drag loop: snap, monitor hopping, all of it."""
        _u32.ReleaseCapture()
        _u32.SendMessageW(self.hwnd, WM_NCLBUTTONDOWN, HTCAPTION, 0)

    def drag(self, hit=None):
        """Move the window with the pointer, then snap like the shell does.

        The shell's own move loop is entered through WM_NCLBUTTONDOWN, but the
        press reaches it from inside a child WebView, and such an injected move
        loop drops out on the first tick. Doing it here keeps the gesture honest:
        the window follows the pointer, and letting go at an edge snaps it.
        """
        if self.is_zoomed():
            # A maximized window comes back to its normal size under the pointer,
            # exactly like the shell does when a title bar is dragged.
            self.restore()
            x, y, w, h = self.rect()
            pt = wt.POINT()
            _u32.GetCursorPos(ctypes.byref(pt))
            self.grab_x = max(1, min(w - 2, pt.x - x))
            self.grab_y = max(1, min(CAPTION_H - 4, pt.y - y))
        else:
            x, y, w, h = self.rect()
            pt = wt.POINT()
            _u32.GetCursorPos(ctypes.byref(pt))
            self.grab_x = max(0, pt.x - x)
            self.grab_y = max(0, pt.y - y)
        self.grab_x = int(self.grab_x)
        self.grab_y = int(self.grab_y)
        self._dragging = True
        _u32.SetCapture(self.hwnd)
        moved = False
        n = 0
        try:
            while True:
                n += 1
                lb = _u32.GetAsyncKeyState(VK_LBUTTON)
                es = _u32.GetAsyncKeyState(VK_ESCAPE)
                if _TRACE:
                    try:
                        with open(_TRACE, "a") as f:
                            f.write("drag tick %d lb=%#x es=%#x\n" % (n, lb, es))
                    except Exception:
                        pass
                if not (lb & 0x8000):
                    break
                if es & 0x8000:
                    break
                _u32.GetCursorPos(ctypes.byref(pt))
                nx, ny = int(pt.x - self.grab_x), int(pt.y - self.grab_y)
                cur = self.rect()
                if nx != cur[0] or ny != cur[1]:
                    _u32.SetWindowPos(self.hwnd, None, nx, ny, 0, 0,
                                      SWP_NOSIZE | SWP_NOZORDER |
                                      SWP_NOACTIVATE)
                    moved = True
                time.sleep(0.012)
        finally:
            _u32.ReleaseCapture()
            self._dragging = False
        if moved:
            try:
                self._snap_after_drag(pt.x, pt.y)
            except Exception:
                pass

    def _snap_after_drag(self, px, py):
        """Dropped with the pointer against an edge? Take that half.

        Windows decides this from the *pointer*, not from the window: only a
        pointer that was pushed into the edge band snaps.  Judging by the window
        rectangle made a window dragged onto the neighbouring display look like
        it had been shoved past that display's right edge -- it became the right
        half of that screen instead of staying where it was dropped.
        """
        left, top, right, bottom = work_area(px, py)
        edge = int(round(16 * self.scale))
        span = right - left
        half = span // 2
        b = self.border
        if py <= top + edge:
            self.maximize()
            return
        if px <= left + edge:
            self.set_rect(left - b, top - b, half + 2 * b, (bottom - top) + 2 * b)
            return
        if px >= right - edge:
            self.set_rect(left + half - b, top - b, half + 2 * b,
                          (bottom - top) + 2 * b)

    def double_click(self):
        _u32.SendMessageW(self.hwnd, WM_NCLBUTTONDBLCLK, HTCAPTION, 0)

    def system_menu(self):
        # SC_KEYMENU with VK_SPACE as the parameter: the very same thing the
        # shell posts when the user presses Alt+Space.
        _u32.PostMessageW(self.hwnd, WM_SYSCOMMAND, 0xF100, 0x20)

    def stop(self):
        self._stop = True
