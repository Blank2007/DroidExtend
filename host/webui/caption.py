# -*- coding: utf-8 -*-
"""The title bar, painted by this process instead of by the page.

Windows decides what a press on the top band of a window means by asking the
window it lands on.  When the page owns that band the answer comes from the
browser and the gesture is whatever the page makes of it; to get the shell's
own move loop -- snap previews, monitor hopping, double click, system menu and
per-monitor DPI -- the band has to be a caption of *this* window.  A window
region carves the band out of the page for that (see window.cut_caption_hole),
and because a carved-out band is no longer painted by the page, this module
paints it: the rows the page would have drawn, in the page's own colours.
"""
import ctypes
from ctypes import wintypes as wt

_gdi = ctypes.WinDLL("gdi32")
_u32 = ctypes.WinDLL("user32", use_last_error=True)


class RECT(ctypes.Structure):
    _fields_ = [("left", ctypes.c_long), ("top", ctypes.c_long),
                ("right", ctypes.c_long), ("bottom", ctypes.c_long)]


class SIZE(ctypes.Structure):
    _fields_ = [("cx", ctypes.c_long), ("cy", ctypes.c_long)]


# --- gdi32 prototypes (64-bit pointers, so every one of them needs a type) ---
_gdi.CreateSolidBrush.restype = wt.HBRUSH
_gdi.CreateSolidBrush.argtypes = [wt.COLORREF]
_gdi.CreatePen.restype = wt.HPEN
_gdi.CreatePen.argtypes = [ctypes.c_int, ctypes.c_int, wt.COLORREF]
_gdi.CreateFontW.restype = wt.HFONT
_gdi.CreateFontW.argtypes = [ctypes.c_int] * 5 + [wt.DWORD] * 8 + [wt.LPCWSTR]
_gdi.CreateRoundRectRgn.restype = wt.HRGN
_gdi.CreateRoundRectRgn.argtypes = [ctypes.c_int] * 6
_gdi.SelectObject.restype = wt.HGDIOBJ
_gdi.SelectObject.argtypes = [wt.HDC, wt.HGDIOBJ]
_gdi.SelectClipRgn.restype = ctypes.c_int
_gdi.SelectClipRgn.argtypes = [wt.HDC, wt.HRGN]
_gdi.DeleteObject.argtypes = [wt.HGDIOBJ]
_gdi.SetBkMode.argtypes = [wt.HDC, ctypes.c_int]
_gdi.SetTextColor.restype = wt.COLORREF
_gdi.SetTextColor.argtypes = [wt.HDC, wt.COLORREF]
_gdi.SetBkColor.restype = wt.COLORREF
_gdi.SetBkColor.argtypes = [wt.HDC, wt.COLORREF]
_gdi.TextOutW.argtypes = [wt.HDC, ctypes.c_int, ctypes.c_int, wt.LPCWSTR, ctypes.c_int]
_gdi.GetTextExtentPoint32W.argtypes = [wt.HDC, wt.LPCWSTR, ctypes.c_int,
                                       ctypes.POINTER(SIZE)]
_gdi.RoundRect.argtypes = [wt.HDC, ctypes.c_int, ctypes.c_int, ctypes.c_int,
                           ctypes.c_int, ctypes.c_int, ctypes.c_int]
_gdi.GetStockObject.restype = wt.HGDIOBJ
_u32.FillRect.argtypes = [wt.HDC, ctypes.POINTER(RECT), wt.HBRUSH]
_u32.GetDC.restype = wt.HDC
_u32.GetDC.argtypes = [wt.HWND]
_u32.ReleaseDC.argtypes = [wt.HWND, wt.HDC]
_u32.GetClientRect.argtypes = [wt.HWND, ctypes.POINTER(RECT)]
_u32.InvalidateRect.argtypes = [wt.HWND, ctypes.POINTER(RECT), wt.BOOL]

NULL_BRUSH = 5
FW_NORMAL = 400
FW_SEMIBOLD = 600
FW_BOLD = 700
CLEARTYPE = 5

DARK = {
    "bg": 0x0E0F12, "fg": 0xECECEC, "dim": 0x9EA1AA, "line": 0x26282C,
    "line2": 0x313438,
    "logo_a": 0xECECEC, "logo_b": 0x9EA1AA, "logo_fg": 0x0E0F12,
}
LIGHT = {
    "bg": 0xF5F7FA, "fg": 0x0E0F12, "dim": 0x5D5D5D, "line": 0xE7E9ED,
    "line2": 0xD9DCE2,
    "logo_a": 0xECECEC, "logo_b": 0x9EA1AA, "logo_fg": 0x0E0F12,
}


def _c(rgb):
    """0xRRGGBB as the 0x00BBGGRR that gdi32 wants."""
    return ((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF)


def _blend(a, b, t):
    out = 0
    for shift in (16, 8, 0):
        ca = (a >> shift) & 0xFF
        cb = (b >> shift) & 0xFF
        out |= int(round(ca + (cb - ca) * t)) << shift
    return out


class Caption(object):
    """Lays the page's title bar out in device pixels and paints it."""

    def __init__(self, scale=1.0, dark=True):
        self.scale = float(scale or 1.0)
        self.dark = bool(dark)
        self.title = "DroidExtend"
        self.sub = ""
        self.ver = ""
        self._fonts = {}

    # ------------------------------------------------------------- settings
    def colors(self):
        return DARK if self.dark else LIGHT

    def set_theme(self, dark):
        if bool(dark) != self.dark:
            self.dark = bool(dark)
            self._fonts.clear()

    def set_text(self, title=None, sub=None, ver=None):
        if title is not None:
            self.title = title
        if sub is not None:
            self.sub = sub
        if ver is not None:
            self.ver = ver

    def px(self, v):
        return int(round(v * self.scale))

    def _font(self, size_css, weight=FW_NORMAL, family="Microsoft YaHei UI"):
        key = (round(size_css, 2), weight, family)
        f = self._fonts.get(key)
        if f:
            return f
        h = self.px(size_css)
        f = _gdi.CreateFontW(-h, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, CLEARTYPE, 0,
                             family)
        self._fonts[key] = f
        return f

    # ----------------------------------------------------------- primitives
    def _text(self, hdc, s, font, color, x, y=None, cap=None):
        old = _gdi.SelectObject(hdc, font)
        _gdi.SetBkMode(hdc, 1)
        _gdi.SetTextColor(hdc, _c(color))
        sz = SIZE()
        _gdi.GetTextExtentPoint32W(hdc, s, len(s), ctypes.byref(sz))
        if y is None:
            y = max(0, int((cap - sz.cy) / 2))
        _gdi.TextOutW(hdc, x, y, s, len(s))
        _gdi.SelectObject(hdc, old)
        return sz

    def _measure(self, hdc, s, font):
        old = _gdi.SelectObject(hdc, font)
        sz = SIZE()
        _gdi.GetTextExtentPoint32W(hdc, s, len(s), ctypes.byref(sz))
        _gdi.SelectObject(hdc, old)
        return sz

    def _fill(self, hdc, l, t, r, b, color):
        br = _gdi.CreateSolidBrush(_c(color))
        rc = RECT(l, t, r, b)
        _u32.FillRect(hdc, ctypes.byref(rc), br)
        _gdi.DeleteObject(br)

    # --------------------------------------------------------------- paint
    def paint(self, hwnd, width):
        """Paint the band at the top of hwnd, width pixels wide."""
        c = self.colors()
        cap = self.px(44)
        h = hwnd if isinstance(hwnd, int) else int(getattr(hwnd, "value", 0) or 0)
        hdc = _u32.GetDC(wt.HWND(h))
        if not hdc:
            return
        try:
            self._fill(hdc, 0, 0, width, cap, c["bg"])
            x = self.px(14)

            # the logo: a rounded, light-to-dark tile with a D on it
            side = self.px(19)
            radius = self.px(6)
            ty = max(0, int((cap - side) / 2))
            rgn = _gdi.CreateRoundRectRgn(x, ty, x + side + 1, ty + side + 1,
                                          radius, radius)
            _gdi.SelectClipRgn(hdc, rgn)
            for row in range(side):
                t = row / float(max(1, side - 1))
                self._fill(hdc, x, ty + row, x + side, ty + row + 1,
                           _blend(c["logo_a"], c["logo_b"], t * 0.9))
            _gdi.SelectClipRgn(hdc, None)
            _gdi.DeleteObject(rgn)
            f_logo = self._font(11, FW_BOLD)
            sz = self._measure(hdc, "D", f_logo)
            self._text(hdc, "D", f_logo, c["logo_fg"],
                       x + int((side - sz.cx) / 2), ty + int((side - sz.cy) / 2))
            x += side + self.px(8)

            f_ttl = self._font(13, FW_SEMIBOLD)
            sz = self._text(hdc, self.title, f_ttl, c["fg"], x, cap=cap)
            x += sz.cx + self.px(8)
            if self.sub:
                f_sub = self._font(12)
                sz = self._text(hdc, self.sub, f_sub, c["dim"], x, cap=cap)
                x += sz.cx + self.px(8)
            if self.ver:
                x += self.px(6)
                f_ver = self._font(10.5)
                sz = self._measure(hdc, self.ver, f_ver)
                padx, pady = self.px(7), self.px(2)
                pw, ph = sz.cx + 2 * padx, sz.cy + 2 * pady + self.px(1)
                py = max(0, int((cap - ph) / 2))
                pen = _gdi.CreatePen(1, 1, _c(c["line2"]))
                old_pen = _gdi.SelectObject(hdc, pen)
                old_br = _gdi.SelectObject(hdc, _gdi.GetStockObject(NULL_BRUSH))
                _gdi.SetBkMode(hdc, 1)
                _gdi.RoundRect(hdc, x, py, x + pw, py + ph, ph, ph)
                _gdi.SelectObject(hdc, old_br)
                _gdi.SelectObject(hdc, old_pen)
                _gdi.DeleteObject(pen)
                self._text(hdc, self.ver, f_ver, c["dim"],
                           x + padx, py + pady)
            # the hair line the page draws under its title bar
            self._fill(hdc, 0, cap - 1, width, cap, c["line"])
        finally:
            _u32.ReleaseDC(wt.HWND(h), hdc)
