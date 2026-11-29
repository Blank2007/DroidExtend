"""Behaviour tests for the cursor fixer, on shapes captured from real machines.

The bug these guard against is the one in issue #5: Windows hands the
capturer a mouse shape that is a solid black slab with the actual cursor
painted on it, and the slab went to the phone as a black square around the
pointer.  The fixer decides by structure -- a colour that fills most of the
shape and its own bounding box is a backdrop -- and these tests pin that
down on four shapes:

  issue5-ibeam   the 48x48 slab the reporter sent, white I on black, no alpha
  colour-arrow   an ordinary arrow captured on a real machine at 125% DPI
  slab-cross     a synthetic solid slab with a white cross through it
  empty          nothing at all, which must never become a shape

The four hard rules, checked on every sample that the fixer touches: no
large solid area left, at least a few pixels of real cursor kept, the size
unchanged, and a normal cursor left byte for byte alone.
"""
import glob
import hashlib
import os
import sys
import unittest

_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
_HOST = os.path.join(_ROOT, "host")
if _HOST not in sys.path:
    sys.path.insert(0, _HOST)

import cursor_fix  # noqa: E402  (after the path fix above)
import cursor_learn  # noqa: E402

SAMPLES = os.path.join(_ROOT, "tests", "cursor_samples")


def load(name):
    """A sample by name, as (w, h, pixels)."""
    paths = glob.glob(os.path.join(SAMPLES, name + "-*.bgra"))
    if not paths:
        raise unittest.SkipTest("sample %s is missing" % name)
    stem = os.path.basename(paths[0])[:-5]
    w, h = (int(v) for v in stem.rsplit("-", 1)[-1].split("x"))
    with open(paths[0], "rb") as f:
        px = bytearray(f.read())
    if len(px) != w * h * 4:
        raise AssertionError("sample %s is %d bytes, expected %d"
                             % (name, len(px), w * h * 4))
    return w, h, px


def solid_stats(w, h, px):
    """How much of the shape is opaque, and how tightly it fills its own box.

    A backdrop shows up as a high pair: most of the shape is opaque, and
    those pixels sit inside a bounding box that has little else in it.
    """
    n = w * h
    pts = [i for i in range(n) if px[i * 4 + 3] >= cursor_fix.OPAQUE]
    if not pts:
        return 0.0, 0.0
    xs = [i % w for i in pts]
    ys = [i // w for i in pts]
    box = (max(xs) - min(xs) + 1) * (max(ys) - min(ys) + 1)
    return float(len(pts)) / box, float(len(pts)) / n


def digest(px):
    return hashlib.md5(bytes(px)).hexdigest()


class FixerTest(unittest.TestCase):
    def test_issue5_slab_is_taken_off(self):
        w, h, px = load("issue5-ibeam")
        before_fill, _ = solid_stats(w, h, px)
        self.assertGreater(before_fill, 0.8, "the sample must start as a slab")
        work = bytearray(px)
        res = cursor_fix.analyse(w, h, work, apply=True)
        self.assertEqual(res["mode"], cursor_fix.MODE_FIXED)
        after_fill, _ = solid_stats(w, h, work)
        self.assertLess(after_fill, 0.45, "a slab was left behind")
        kept = sum(1 for i in range(w * h) if work[i * 4 + 3] >= cursor_fix.OPAQUE)
        self.assertGreaterEqual(kept, 4, "the glyph must survive the fix")

    def test_normal_arrow_is_untouched(self):
        w, h, px = load("colour-arrow")
        work = bytearray(px)
        res = cursor_fix.analyse(w, h, work, apply=True)
        self.assertEqual(res["mode"], cursor_fix.MODE_KEEP)
        self.assertEqual(digest(work), digest(px), "an ordinary cursor must pass through")

    def test_solid_slab_with_a_glyph(self):
        w, h, px = load("slab-cross")
        work = bytearray(px)
        res = cursor_fix.analyse(w, h, work, apply=True)
        self.assertIn(res["mode"], (cursor_fix.MODE_FIXED, cursor_fix.MODE_DROP))
        fill, _ = solid_stats(w, h, work)
        self.assertLess(fill, 0.45, "the slab is still there")

    def test_empty_shape_never_becomes_a_cursor(self):
        w, h, px = load("empty")
        work = bytearray(px)
        res = cursor_fix.analyse(w, h, work, apply=True)
        self.assertEqual(res["mode"], cursor_fix.MODE_DROP)
        self.assertEqual(sum(1 for i in range(w * h) if work[i * 4 + 3] > 0), 0)

    def test_every_fixed_sample_loses_its_backdrop(self):
        for path in sorted(glob.glob(os.path.join(SAMPLES, "*.bgra"))):
            stem = os.path.basename(path)[:-5]
            w, h = (int(v) for v in stem.rsplit("-", 1)[-1].split("x"))
            with open(path, "rb") as f:
                px = bytearray(f.read())
            work = bytearray(px)
            res = cursor_fix.analyse(w, h, work, apply=True)
            if res["mode"] == cursor_fix.MODE_KEEP:
                continue          # nothing claimed, nothing to check
            fill, _ = solid_stats(w, h, work)
            self.assertLess(fill, 0.45, "%s still has a solid area" % stem)
            self.assertEqual(len(work), len(px), "%s changed size" % stem)


class ProbeTest(unittest.TestCase):
    def test_probe_writes_a_profile(self):
        # Regression: probe() reads and writes the profile with io.open, but
        # the module never imported io -- every stream start logged
        # "光标体检出错: name 'io' is not defined" and no profile was ever
        # written, while the stream itself looked perfectly fine.
        import shutil
        import tempfile
        d = tempfile.mkdtemp(prefix="dx-cur-")
        try:
            first = cursor_learn.probe(root=d)
            if first is None:
                self.skipTest("no cursor could be read on this machine")
            path = os.path.join(d, "cursor-profile.json")
            self.assertTrue(os.path.isfile(path), "the profile is written to disk")
            again = cursor_learn.probe(root=d)
            self.assertIsNotNone(again, "the second run reads it back")
            self.assertEqual(again.get("created"), first.get("created"))
        finally:
            shutil.rmtree(d, ignore_errors=True)


class MonochromeTest(unittest.TestCase):
    def test_the_four_xor_states(self):
        # A 2x2 cursor: AND on top, XOR underneath.  The four combinations of
        # the two bits are transparent, black, white and "invert the screen".
        w = h = 2
        mask = [[1, 0],
                [1, 0],
                [0, 1],
                [1, 0]]
        px, counts = cursor_learn._mono_bgra(mask, w, h)
        self.assertEqual(counts, {"clear": 1, "white": 1, "black": 1, "invert": 1})
        # Pixel order is (0,0) clear, (1,0) white, (0,1) invert, (1,1) black.
        self.assertEqual(px[3], 0, "transparent stays transparent")
        self.assertEqual(tuple(px[4:8]), (255, 255, 255, 255), "white paints white")
        self.assertEqual(px[11], 0, "invert has no colour of its own")
        self.assertEqual(tuple(px[12:16]), (0, 0, 0, 255), "black paints black")


if __name__ == "__main__":
    unittest.main()