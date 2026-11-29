"""What the cursors on this machine look like, learned once and written down.

The capturer does not need this file to work.  It judges every shape it is
handed by structure -- if a shape is mostly one colour filling its own
bounding box, that colour is a backdrop, not part of the cursor (see
clear_box_shape in tools/native/DroidCapture.cpp).  That judgement covers
every cursor, whether or not it was ever seen before.

So what is this for?  A record.  The first time DroidExtend streams on a
machine it looks at all the cursors Windows has -- by reading them, not by
swapping them in and watching a capture come back -- and writes down what
each one is made of: how much of it is transparent, how much is solid
black, whether it went through the duplicate-and-fix path.  When a user
reports a cursor that still looks wrong, the profile says which kind it was
and what the capturer would have done with it, without asking the user to
run anything.

Reading the cursors is also the only part that needs no screen, no
capturer and no admin rights: LoadCursor and GetIconInfo hand over the
bitmaps the cursor is drawn from, in a hundredth of a second.
"""

import ctypes
import io
import json
import os
import platform
import struct
import time
import zipfile
from ctypes import wintypes as wt

import cursor_fix
import i18n
import paths
from version import APP_VERSION

# The system cursors, in the order they are walked.  These are the IDC_*
# values Windows itself uses; the last two exist since Windows 8 and are
# simply missing on older systems, which is why _learn_one may return None.
CATALOG = [
    (32512, "arrow"),
    (32513, "ibeam"),
    (32649, "hand"),
    (32514, "wait"),
    (32650, "appstarting"),
    (32515, "cross"),
    (32646, "move"),
    (32645, "size_ns"),
    (32644, "size_we"),
    (32642, "size_nwse"),
    (32643, "size_nesw"),
    (32648, "no"),
    (32651, "help"),
    (32671, "pen"),
    (32672, "location"),
]

user32 = ctypes.WinDLL("user32", use_last_error=True)
gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)
gdi32.GetDeviceCaps.argtypes = [wt.HDC, ctypes.c_int]
gdi32.GetDeviceCaps.restype = ctypes.c_int


class ICONINFO(ctypes.Structure):
    _fields_ = [("fIcon", wt.BOOL), ("xHotspot", wt.DWORD), ("yHotspot", wt.DWORD),
                ("hbmMask", wt.HANDLE), ("hbmColor", wt.HANDLE)]


class BITMAP(ctypes.Structure):
    _fields_ = [("bmType", wt.LONG), ("bmWidth", wt.LONG), ("bmHeight", wt.LONG),
                ("bmWidthBytes", wt.LONG), ("bmPlanes", wt.WORD),
                ("bmBitsPixel", wt.WORD), ("bmBits", ctypes.c_void_p)]


class BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [("biSize", wt.DWORD), ("biWidth", wt.LONG), ("biHeight", wt.LONG),
                ("biPlanes", wt.WORD), ("biBitCount", wt.WORD),
                ("biCompression", wt.DWORD), ("biSizeImage", wt.DWORD),
                ("biXPelsPerMeter", wt.LONG), ("biYPelsPerMeter", wt.LONG),
                ("biClrUsed", wt.DWORD), ("biClrImportant", wt.DWORD)]

user32.LoadCursorW.argtypes = [wt.HINSTANCE, wt.LPCWSTR]
user32.LoadCursorW.restype = wt.HANDLE
user32.GetIconInfo.argtypes = [wt.HANDLE, ctypes.POINTER(ICONINFO)]
user32.GetIconInfo.restype = wt.BOOL
user32.GetDC.argtypes = [wt.HWND]
user32.GetDC.restype = wt.HDC
user32.ReleaseDC.argtypes = [wt.HWND, wt.HDC]
gdi32.GetObjectW.argtypes = [wt.HANDLE, ctypes.c_int, ctypes.c_void_p]
gdi32.GetObjectW.restype = ctypes.c_int
gdi32.GetBitmapBits.argtypes = [wt.HANDLE, wt.LONG, ctypes.c_void_p]
gdi32.GetBitmapBits.restype = wt.LONG
gdi32.CreateCompatibleDC.argtypes = [wt.HDC]
gdi32.CreateCompatibleDC.restype = wt.HDC
gdi32.DeleteDC.argtypes = [wt.HDC]
gdi32.GetDIBits.argtypes = [wt.HDC, wt.HANDLE, wt.UINT, wt.UINT, ctypes.c_void_p,
                            ctypes.POINTER(BITMAPINFOHEADER), wt.UINT]
gdi32.GetDIBits.restype = ctypes.c_int
gdi32.DeleteObject.argtypes = [wt.HANDLE]

def _make_dpi_aware():
    """Coordinates here are physical pixels, so say so before using any."""
    try:
        # DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, Windows 10 1703 and up.
        user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
        return
    except Exception:
        pass
    try:
        ctypes.WinDLL("shcore").SetProcessDpiAwareness(2)
    except Exception:
        try:
            user32.SetProcessDPIAware()
        except Exception:
            pass


def profile_path(root=None):
    """Where the note about this machine lives: inside the install directory.

    data_dir() is the program directory unless %DROIDEXTEND_HOME% says
    otherwise, which keeps the promise that uninstalling takes everything
    with it (see the [UninstallDelete] section of the installer script).
    """
    return os.path.join(root or paths.data_dir(), "cursor-profile.json")


def load(root=None):
    """The profile written by an earlier run, or None."""
    try:
        with io.open(profile_path(root), "r", encoding="utf-8") as f:
            prof = json.load(f)
    except (IOError, OSError, ValueError):
        return None
    if not isinstance(prof, dict) or not prof.get("shapes"):
        return None
    return prof


def save(profile, root=None):
    """Write the profile in one step, so a crash cannot leave half a file."""
    path = profile_path(root)
    tmp = path + ".tmp"
    try:
        folder = os.path.dirname(path)
        if folder and not os.path.isdir(folder):
            os.makedirs(folder)
        with io.open(tmp, "w", encoding="utf-8") as f:
            f.write(json.dumps(profile, ensure_ascii=False, indent=1))
        os.replace(tmp, path)
        return True
    except (IOError, OSError):
        try:
            os.remove(tmp)
        except OSError:
            pass
        return False


def machine():
    """How to tell this machine apart from another one with the same install."""
    _make_dpi_aware()
    try:
        name = platform.node() or "?"
    except Exception:
        name = "?"
    return "%s|%dx%d" % (name, user32.GetSystemMetrics(0), user32.GetSystemMetrics(1))


def needs_probe(root=None, profile=None):
    """True when this install has never looked at its cursors."""
    return profile is None and load(root) is None


def _rows(hbm, w, h):
    """The bits of a 1bpp bitmap, one list of 0/1 per row."""
    width_bytes = ((w + 31) // 32) * 4
    buf = ctypes.create_string_buffer(width_bytes * h)
    if gdi32.GetBitmapBits(hbm, width_bytes * h, buf) <= 0:
        return None
    raw = buf.raw
    rows = []
    for y in range(h):
        line = raw[y * width_bytes:(y + 1) * width_bytes]
        rows.append([(line[x >> 3] >> (7 - (x & 7))) & 1 for x in range(w)])
    return rows


def _mono_bgra(mask, w, h):
    """Turn the AND/XOR pair of a monochrome cursor into BGRA pixels.

    The two halves of a mask bitmap mean, per pixel: (AND=1, XOR=0) is
    transparent, (0, 0) paints black, (0, 1) paints white, and (1, 1) asks
    the screen to invert itself -- there is no colour for that, so it is
    recorded separately and left transparent here.
    """
    px = bytearray(w * h * 4)
    counts = {"clear": 0, "black": 0, "white": 0, "invert": 0}
    for y in range(h):
        for x in range(w):
            and_bit = mask[y][x]
            xor_bit = mask[y + h][x]
            i = (y * w + x) * 4
            if and_bit and not xor_bit:
                counts["clear"] += 1
            elif not and_bit and xor_bit:
                px[i] = px[i + 1] = px[i + 2] = 255
                px[i + 3] = 255
                counts["white"] += 1
            elif not and_bit and not xor_bit:
                px[i + 3] = 255
                counts["black"] += 1
            else:
                counts["invert"] += 1
    return px, counts


def _color_bgra(hbm, w, h):
    """The pixels of a 32bpp cursor bitmap, top row first."""
    hdc = gdi32.CreateCompatibleDC(None)
    if not hdc:
        return None
    try:
        header = BITMAPINFOHEADER()
        header.biSize = ctypes.sizeof(BITMAPINFOHEADER)
        header.biWidth = w
        header.biHeight = -h          # top-down, the way the shape is stored
        header.biPlanes = 1
        header.biBitCount = 32
        header.biCompression = 0      # BI_RGB
        buf = ctypes.create_string_buffer(w * h * 4)
        if gdi32.GetDIBits(hdc, hbm, 0, h, buf, ctypes.byref(header), 0) <= 0:
            return None
        return bytearray(buf.raw)
    finally:
        gdi32.DeleteDC(hdc)

def _learn_one(cursor_id, kind):
    """Read one system cursor and say what it is made of, or None."""
    handle = user32.LoadCursorW(None, ctypes.cast(ctypes.c_void_p(cursor_id), wt.LPCWSTR))
    if not handle:
        return None
    info = ICONINFO()
    if not user32.GetIconInfo(handle, ctypes.byref(info)):
        return None
    try:
        bm = BITMAP()
        if not info.hbmMask or not gdi32.GetObjectW(info.hbmMask, ctypes.sizeof(BITMAP),
                                                    ctypes.byref(bm)):
            return None
        w = int(bm.bmWidth)
        total_h = abs(int(bm.bmHeight))
        hh = total_h // 2 or total_h
        # A cursor is at most a few hundred pixels on a side; anything else is
        # a bitmap that is not a cursor and is not worth reading.
        if w <= 0 or hh <= 0 or w > 512 or hh > 512:
            return None
        entry = {"kind": kind, "w": w, "h": hh,
                 "hot": [int(info.xHotspot), int(info.yHotspot)],
                 "mono": not bool(info.hbmColor)}
        if info.hbmColor:
            px = _color_bgra(info.hbmColor, w, hh)
            if px is None:
                return None
        else:
            mask = _rows(info.hbmMask, w, total_h)
            if mask is None:
                return None
            px, counts = _mono_bgra(mask, w, hh)
            entry.update(counts)
    finally:
        # GetIconInfo hands over two bitmaps that are ours to destroy.
        if info.hbmMask:
            gdi32.DeleteObject(info.hbmMask)
        if info.hbmColor:
            gdi32.DeleteObject(info.hbmColor)
    res = cursor_fix.analyse(w, hh, px)
    entry.update({"mode": res["mode"], "size": round(res.get("size_ratio", 0.0), 2),
                  "fill": round(res.get("fill_ratio", 0.0), 2), "bg": res.get("bg", ""),
                  "invert": bool(res.get("inverted")), "why": res.get("why", "")})
    return entry, px


def _bmp24(path, w, h, px, back=(206, 208, 212)):
    """A BMP of the shape on a light background, so it opens anywhere.

    The pixels are BGRA with real alpha; compositing onto grey is what makes
    a cursor with a shadow legible in a picture viewer that ignores alpha.
    """
    stride = (w * 3 + 3) & ~3
    pad = stride - w * 3
    data = bytearray()
    for y in range(h - 1, -1, -1):     # BMP rows run bottom to top
        for x in range(w):
            i = (y * w + x) * 4
            b, g, r, a = px[i], px[i + 1], px[i + 2], px[i + 3]
            f = a / 255.0
            data += bytes((int(b * f + back[2] * (1 - f)),
                           int(g * f + back[1] * (1 - f)),
                           int(r * f + back[0] * (1 - f))))
        data += b"\x00" * pad
    header = struct.pack("<2sIHHI", b"BM", 14 + 40 + len(data), 0, 0, 54)
    info = struct.pack("<IiiHHIIiiII", 40, w, h, 1, 24, 0, len(data), 0, 0, 0, 0)
    with open(path, "wb") as f:
        f.write(header + info + data)


def _verdict(mode):
    if mode == cursor_fix.MODE_FIXED:
        return "底板已抠掉，只留笔画 (backdrop removed)"
    if mode == cursor_fix.MODE_DROP:
        return "整块没有笔画，不画 (nothing left, not drawn)"
    return "普通光标，原样显示 (passes through)"


def _system_lines():
    """What the machine is, in the terms a bug report needs."""
    lines = []
    try:
        lines.append("Windows: %s" % platform.platform())
        lines.append("build: %s" % platform.version())
        lines.append("machine: %s" % machine())
        hdc = user32.GetDC(None)
        if hdc:
            try:
                dpi = gdi32.GetDeviceCaps(hdc, 88)      # LOGPIXELSX
                lines.append("dpi: %d (%d%%)" % (dpi, round(dpi * 100 / 96)))
            finally:
                user32.ReleaseDC(None, hdc)
        lines.append("python: %s" % platform.python_version())
    except Exception as e:
        lines.append("system: %s" % e)
    return lines


def report(root=None, log=None, extra=None):
    """Write a zip that answers "why does my cursor look wrong".

    Only the user clicking the check runs this; nothing here happens during
    a normal stream.  The zip holds, for every system cursor: the pixels as
    Windows hands them over, the same shape after the fixer is done with it,
    and what the fixer decided.  Every file is plain BMP or text, so it can
    be opened without DroidExtend.
    Returns the path of the zip, or None when it could not be written.
    """
    say = log or (lambda s: None)
    root = root or paths.data_dir()
    _make_dpi_aware()
    out_dir = os.path.join(root, "diagnostics")
    try:
        os.makedirs(out_dir, exist_ok=True)
    except Exception as e:
        say(i18n.t("  建不了目录 %s：%s", "  cannot create %s: %s") % (out_dir, e))
        return None
    stamp = time.strftime("%Y%m%d-%H%M%S")
    zip_path = os.path.join(out_dir, "cursor-report-%s.zip" % stamp)
    rows = []
    try:
        zf = zipfile.ZipFile(zip_path, "w", zipfile.ZIP_DEFLATED)
    except Exception as e:
        say(i18n.t("  写不了 %s：%s", "  cannot write %s: %s") % (zip_path, e))
        return None
    with zf:
        for cursor_id, kind in CATALOG:
            try:
                got = _learn_one(cursor_id, kind)
            except Exception as e:
                rows.append("%-12s 读不出来 (%s)" % (kind, e))
                continue
            if got is None:
                rows.append("%-12s 这台机器上没有这个光标" % kind)
                continue
            entry, px = got
            w, h = entry["w"], entry["h"]
            work = bytearray(px)
            fixed = cursor_fix.analyse(w, h, work, apply=True)
            stem = "shapes/%s-%dx%d" % (kind, w, h)
            zf.writestr(stem + ".bgra", bytes(px))
            tmp = os.path.join(out_dir, "_s.bmp")
            try:
                _bmp24(tmp, w, h, px)
                zf.write(tmp, stem + "-raw.bmp")
                _bmp24(tmp, w, h, work)
                zf.write(tmp, stem + "-fixed.bmp")
            finally:
                try:
                    os.remove(tmp)
                except OSError:
                    pass
            rows.append("%-12s %2dx%-2d hotspot %d,%d  %s  %s  判定=%s%s"
                        % (kind, w, h, entry["hot"][0], entry["hot"][1],
                           "单色位图" if entry.get("mono") else "彩色位图",
                           "rgb" + fixed.get("bg", "") if fixed.get("bg") else "",
                           _verdict(fixed["mode"]),
                           ("，" + fixed["why"])
                           if fixed.get("why") and fixed["mode"] != cursor_fix.MODE_KEEP
                           else ""))
        lines = ["DroidExtend 光标绘制报告 / cursor report",
                 "生成时间 generated: %s" % time.strftime("%Y-%m-%d %H:%M:%S"),
                 "DroidExtend: %s" % APP_VERSION, ""]
        lines += _system_lines()
        for k, v in (extra or {}).items():
            if k == "log":
                continue        # it goes in its own file below
            if isinstance(v, (list, tuple)):
                lines += [str(x) for x in v]
            elif v:
                lines.append("%s: %s" % (k, v))
        lines += ["", "每种系统光标（原始 / 处理之后两张图在 shapes/ 里）:", ""]
        lines += rows
        lines += ["", "读数说明：",
                  "  底板已抠掉 = 采集器认出这一块实心颜色是底板，把它去掉，只画光标本身。",
                  "  整块没有笔画 = 抠完之后一个像素都不剩，判定它不是光标，不画到平板上。",
                  "  普通光标 = 没有底板，原样送出。",
                  "  如果某个光标在平板上的样子仍然不对，请附一张手机拍的屏幕照片。"]
        zf.writestr("report.txt", "\r\n".join(lines) + "\r\n")
        try:
            with open(profile_path(root), "r", encoding="utf-8") as f:
                zf.writestr("profile.json", f.read())
        except Exception:
            pass
        text = (extra or {}).get("log")
        if text:
            zf.writestr("log.txt", text)
    say(i18n.t("  光标绘制报告已生成：%s", "  Cursor report written: %s") % zip_path)
    return zip_path


def _signature(shapes):
    """What has to match for a second look to say nothing new."""
    if not shapes:
        return ()
    return tuple((s.get("kind"), s.get("w"), s.get("h"), tuple(s.get("hot") or ()),
                  s.get("mono"), s.get("mode")) for s in shapes)


def probe(log=None, root=None):
    """Read every system cursor once and write the profile.

    Nothing is swapped, captured or moved: the bitmaps come straight from
    LoadCursor, so this takes a few dozen milliseconds and cannot disturb the
    desktop.  Identical answers are not written again.
    Returns the profile, or None when no cursor could be read -- the
    capturer works either way, so a failure here is only a lost note.
    """
    say = log or (lambda s: None)
    _make_dpi_aware()
    shapes = []
    for cursor_id, kind in CATALOG:
        try:
            got = _learn_one(cursor_id, kind)
        except Exception:
            got = None
        if got is not None:
            shapes.append(got[0])
    if not shapes:
        say(i18n.t("  光标体检跳过：一个光标也没读到",
                  "  cursor check skipped: no cursor could be read"))
        return None
    old = load(root)
    first = old is None
    # Reading the cursors costs a few dozen milliseconds, so it is done on
    # every stream rather than once per install: a user who installs another
    # cursor pack is picked up the next time they press start, without
    # anything to remember or to re-run.  Nothing is written when the answer
    # has not changed, which is every start but the first and the rare one
    # that follows a new cursor pack.
    if not first and old.get("machine") == machine() \
            and _signature(old.get("shapes")) == _signature(shapes):
        return old
    now = time.strftime("%Y-%m-%d %H:%M:%S")
    profile = {"version": 2, "app": "DroidExtend", "machine": machine(),
               "created": (old or {}).get("created", now), "updated": now,
               "version_app": APP_VERSION, "shapes": shapes}
    if not save(profile, root):
        say(i18n.t("  光标体检跳过：写不了 %s",
                  "  cursor check skipped: cannot write %s") % profile_path(root))
        return None
    if not first:
        say(i18n.t("  光标类型变了，已重新记录 %d 种。",
                  "  The cursors changed; %d shapes recorded again.") % len(shapes))
        return profile
    fixed = [s for s in shapes if s.get("mode") == cursor_fix.MODE_FIXED]
    mono = [s for s in shapes if s.get("mono")]
    say(i18n.t("  光标体检完成：认识 %d 种光标，%d 种要经过去底板处理，%d 种是单色位图。",
              "  cursor check done: %d cursors learned, %d go through the slab "
              "step, %d are monochrome bitmaps.")
        % (len(shapes), len(fixed), len(mono)))
    return profile