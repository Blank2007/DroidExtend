# -*- coding: utf-8 -*-
r"""Draw the DroidExtend icon set.

The mark is the product in one glance: a desktop display and a phone side by
side, one green line travelling between them.  Everything is drawn here so the
taskbar icon, the installer, the tray and the Android launcher cannot drift
apart.

    C:\Python314\python.exe tools\make_icon.py

Writes DroidExtend.ico and the five Android mipmap densities.  Pillow only.
"""
import os
import struct

from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
ANDROID_RES = os.path.join(ROOT, "android", "res")

SS = 4                      # supersampling factor
W = 256                     # design grid
RADIUS = 56                 # tile corner radius on the 256 grid

DARK_TOP = (0x2A, 0x2D, 0x33)
DARK_BOTTOM = (0x0C, 0x0D, 0x10)
EDGE = (0x3C, 0x40, 0x47, 255)
WHITE = (0xEB, 0xED, 0xF0, 255)
GREEN = (0x10, 0xA3, 0x7F, 255)

# Android adaptive icon background, kept in step with colors.xml.
BG_FLAT = (0x16, 0x18, 0x1C)


def _vertical_gradient(size, top, bottom):
    strip = Image.new("RGB", (1, size))
    d = ImageDraw.Draw(strip)
    for y in range(size):
        t = y / (size - 1.0)
        d.point((0, y), tuple(int(top[i] + (bottom[i] - top[i]) * t) for i in range(3)))
    return strip.resize((size, size), Image.BILINEAR)


def _mark(d, S, k):
    """Monitor, phone and the green line, on the 256 grid scaled by k."""
    def X(v):
        return v * k

    def U(v):
        return v * k

    st = max(1, int(round(7.0 * U(1))))

    # monitor
    d.rounded_rectangle([X(24), X(62), X(150), X(136)], radius=int(U(11)),
                        outline=WHITE, width=st)
    # neck and foot
    d.rectangle([X(82), X(133), X(92), X(154)], fill=WHITE)
    d.rounded_rectangle([X(58), X(150), X(116), X(164)], radius=int(U(6)), fill=WHITE)
    # phone
    d.rounded_rectangle([X(172), X(56), X(220), X(190)], radius=int(U(13)),
                        outline=WHITE, width=st)
    # the picture travelling across
    d.rounded_rectangle([X(40), X(94), X(134), X(104)], radius=int(U(5)), fill=GREEN)


def draw_tile(size, round_bg=False):
    """The whole icon: gradient tile plus the mark."""
    S = int(size * SS)
    k = S / float(W)
    im = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    base = _vertical_gradient(S, DARK_TOP, DARK_BOTTOM).convert("RGBA")
    mask = Image.new("L", (S, S), 0)
    md = ImageDraw.Draw(mask)
    if round_bg:
        md.ellipse([0, 0, S - 1, S - 1], fill=255)
    else:
        md.rounded_rectangle([0, 0, S - 1, S - 1], radius=int(RADIUS * k), fill=255)
    im.paste(base, (0, 0), mask)
    d = ImageDraw.Draw(im)
    if not round_bg:
        # a hairline keep the tile readable on a dark taskbar
        d.rounded_rectangle([0, 0, S - 1, S - 1], radius=int(RADIUS * k),
                            outline=EDGE, width=max(1, int(round(1.5 * k))))
    _mark(d, S, k)
    return im.resize((size, size), Image.LANCZOS)


def draw_foreground(size):
    """Adaptive-icon foreground: the mark alone, inside the 66 dp safe zone."""
    S = int(size * SS)
    tmp = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(tmp)
    _mark(d, S, S / float(W))
    target = int(round(S * 0.68))
    small = tmp.resize((target, target), Image.LANCZOS)
    out = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    off = (S - target) // 2
    out.alpha_composite(small, (off, off))
    return out.resize((size, size), Image.LANCZOS)


def write_ico(path, sizes=(16, 24, 32, 48, 64, 128, 256)):
    """Pack PNG frames into an .ico, one frame per size drawn natively."""
    frames = []
    for s in sizes:
        import io
        buf = io.BytesIO()
        draw_tile(s).save(buf, format="PNG", optimize=True)
        frames.append((s, buf.getvalue()))
    header = struct.pack("<HHH", 0, 1, len(frames))
    offset = len(header) + 16 * len(frames)
    entries = b""
    blobs = b""
    for s, data in frames:
        entries += struct.pack("<BBBBHHII", 0 if s >= 256 else s, 0 if s >= 256 else s,
                               0, 0, 1, 32, len(data), offset)
        blobs += data
        offset += len(data)
    with open(path, "wb") as f:
        f.write(header + entries + blobs)
    return path


DENSITIES = (("mdpi", 1), ("hdpi", 1.5), ("xhdpi", 2), ("xxhdpi", 3), ("xxxhdpi", 4))


def write_android():
    made = []
    for name, mult in DENSITIES:
        d = os.path.join(ANDROID_RES, "mipmap-" + name)
        if not os.path.isdir(d):
            continue
        legacy = int(round(48 * mult))
        fg = int(round(108 * mult))
        draw_tile(legacy).save(os.path.join(d, "ic_launcher.png"))
        draw_tile(legacy, round_bg=True).save(os.path.join(d, "ic_launcher_round.png"))
        draw_foreground(fg).save(os.path.join(d, "ic_launcher_foreground.png"))
        made.append(d)
    return made


def main():
    ico = write_ico(os.path.join(ROOT, "DroidExtend.ico"))
    print("ico    %s (%d bytes)" % (ico, os.path.getsize(ico)))
    for d in write_android():
        print("android %s" % os.path.relpath(d, ROOT))
    prev = os.path.join(os.environ.get("TEMP", "."), "dx_icon_preview.png")
    sheet = Image.new("RGB", (700, 150), (0x1B, 0x1C, 0x1F))
    x = 16
    for s in (128, 64, 48, 32, 16):
        ic = draw_tile(s)
        sheet.paste(ic, (x, 16), ic)
        x += s + 16
    x = 320
    for s in (128, 64, 48, 32, 16):
        ic = draw_foreground(s)
        sheet.paste(ic, (x, 16), ic)
        x += s + 16
    sheet.save(prev)
    print("preview %s" % prev)


if __name__ == "__main__":
    main()
