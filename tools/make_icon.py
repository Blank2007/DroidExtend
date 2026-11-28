r"""Draw the DroidExtend icon set.

The mark is the same one the window's title bar draws: a rounded tile with a
heavy D on it.  Task bar, tray, installer, shortcuts and the Android launcher
all come from here, so they cannot drift apart.

    C:\Python314\python.exe tools\make_icon.py

Writes DroidExtend.ico and the five Android mipmap densities.  Pillow only.
"""
import io
import os
import struct

from PIL import Image, ImageDraw, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
ANDROID_RES = os.path.join(ROOT, "android", "res")

SS = 4                      # supersampling factor
W = 256                     # design grid
RADIUS = 56                 # tile corner radius on the 256 grid

TILE_TOP = (0xEC, 0xEC, 0xEC)
TILE_BOTTOM = (0x9E, 0xA1, 0xAA)
INK = (0x0E, 0x0F, 0x12)
EDGE = (0xC6, 0xC9, 0xCE, 255)

# Android shows an adaptive icon's foreground in the middle 72 dp of its
# 108 dp canvas, so the letter has to be 72/108 of the size it has on the
# desktop tile to look the same on the home screen.
FG_RATIO = 0.46

FONT_CANDIDATES = ("C:/Windows/Fonts/msyhbd.ttc", "C:/Windows/Fonts/segoeuib.ttf",
                   "C:/Windows/Fonts/arialbd.ttf")


def _font(size):
    for path in FONT_CANDIDATES:
        if os.path.isfile(path):
            return ImageFont.truetype(path, size)
    return ImageFont.load_default()


def _tile_gradient(size, diagonal=False):
    strip = Image.new("RGB", (1, size))
    d = ImageDraw.Draw(strip)
    for y in range(size):
        t = (y / (size - 1.0)) * 0.9
        d.point((0, y), tuple(int(TILE_TOP[i] + (TILE_BOTTOM[i] - TILE_TOP[i]) * t)
                             for i in range(3)))
    return strip.resize((size, size), Image.BILINEAR)


def _draw_letter(d, S, ratio=0.66, dy=0.0, colour=INK):
    f = _font(int(round(S * ratio)))
    bb = d.textbbox((0, 0), "D", font=f)
    tw, th = bb[2] - bb[0], bb[3] - bb[1]
    x = (S - tw) / 2.0 - bb[0]
    y = (S - th) / 2.0 - bb[1] + S * dy
    d.text((x, y), "D", font=f, fill=colour)


def draw_tile(size, round_bg=False):
    """The whole icon: light tile plus the D."""
    S = int(size * SS)
    k = S / float(W)
    im = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    mask = Image.new("L", (S, S), 0)
    md = ImageDraw.Draw(mask)
    if round_bg:
        md.ellipse([0, 0, S - 1, S - 1], fill=255)
    else:
        md.rounded_rectangle([0, 0, S - 1, S - 1], radius=int(RADIUS * k), fill=255)
    im.paste(_tile_gradient(S).convert("RGBA"), (0, 0), mask)
    d = ImageDraw.Draw(im)
    if not round_bg:
        # keep the light tile from melting into a white Explorer background
        d.rounded_rectangle([0, 0, S - 1, S - 1], radius=int(RADIUS * k),
                            outline=EDGE, width=max(1, int(round(1.5 * k))))
    _draw_letter(d, S, 0.66, -0.01)
    return im.resize((size, size), Image.LANCZOS)


def draw_background(size):
    """Adaptive-icon background: the same gradient, filling the whole canvas."""
    S = int(size * SS)
    return _tile_gradient(S).resize((size, size), Image.LANCZOS)


def draw_foreground(size):
    """Adaptive-icon foreground: the letter, sized like the desktop tile."""
    S = int(size * SS)
    im = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    _draw_letter(d, S, FG_RATIO, -0.01)
    return im.resize((size, size), Image.LANCZOS)


def write_ico(path, sizes=(16, 24, 32, 48, 64, 128, 256)):
    """Pack PNG frames into an .ico, one frame per size drawn natively."""
    frames = []
    for s in sizes:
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
        canvas = int(round(108 * mult))
        draw_tile(legacy).save(os.path.join(d, "ic_launcher.png"))
        draw_tile(legacy, round_bg=True).save(os.path.join(d, "ic_launcher_round.png"))
        draw_background(canvas).save(os.path.join(d, "ic_launcher_background.png"))
        draw_foreground(canvas).save(os.path.join(d, "ic_launcher_foreground.png"))
        made.append(d)
    return made


def main():
    ico = write_ico(os.path.join(ROOT, "DroidExtend.ico"))
    print("ico    %s (%d bytes)" % (ico, os.path.getsize(ico)))
    for d in write_android():
        print("android %s" % os.path.relpath(d, ROOT))
    prev = os.path.join(os.environ.get("TEMP", "."), "dx_icon_preview.png")
    sheet = Image.new("RGB", (760, 260), (0x1B, 0x1C, 0x1F))
    x = 16
    for s in (128, 64, 48, 32, 24, 16):
        ic = draw_tile(s)
        sheet.paste(ic, (x, 24), ic)
        x += s + 16
    # simulate the adaptive icon: background + foreground, cropped to 72/108
    S = 216
    ad = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    ad.alpha_composite(draw_background(S).convert("RGBA"))
    ad.alpha_composite(draw_foreground(S).convert("RGBA"))
    inner = ad.crop((int(S * 0.1667), int(S * 0.1667), int(S * 0.8333), int(S * 0.8333)))
    sheet.paste(inner.resize((160, 160), Image.LANCZOS), (560, 24), inner.resize((160, 160), Image.LANCZOS))
    sheet.save(prev)
    print("preview %s" % prev)


if __name__ == "__main__":
    main()
