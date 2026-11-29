"""What a cursor shape really is, and what has to be done before it is drawn.

This is the Python copy of clear_box_shape() in tools/native/DroidCapture.cpp.
The capturer runs it before it hands a shape to the video processor; this copy
exists because the self-check has to look at the same shapes and remember what
it learned, and because the decision then has a test that does not need the
native tool to be built.  The two are meant to stay identical: a change in one
is a change in both.

A cursor is normally thin -- a small glyph on a transparent field.  An inverting
cursor is not: Windows hands the duplication a shape whose backdrop is an opaque
rectangle of one colour with the glyph punched into it, and painting that
rectangle is the black box reported in issue #5.  Structure tells the two apart:
a slab is an almost perfectly filled rectangle covering most of the shape, and a
real cursor never looks like that -- an arrow, an I-beam and a hand all fill well
under 85 % of their own bounding box, whatever size the shape is.
"""

MODE_KEEP = 0
MODE_FIXED = 1
MODE_DROP = 2

SLAB_SIZE_RATIO = 0.45
SLAB_FILL_RATIO = 0.85
OPAQUE = 200
CLEAR = 8


def analyse(w, h, px, apply=False):
    """Return the verdict for one BGRA shape.

    px is a bytearray of w*h*4 bytes, one B, G, R, A quad per pixel -- the
    layout DXGI_OUTDUPL_POINTER_SHAPE_INFO uses for a COLOR pointer.  With
    apply=true the pixels are rewritten in place, exactly as the capturer
    rewrites them; otherwise the result carries the rewritten copy in
    "pixels" and the input is left alone.
    """
    n = w * h
    res = {"width": w, "height": h, "mode": MODE_KEEP}
    if w < 3 or h < 3 or len(px) < n * 4:
        res["why"] = "the shape is too small to judge"
        return res

    a = px if apply else bytearray(px)

    empty = 0
    for i in range(n):
        if a[i * 4 + 3] <= CLEAR:
            empty += 1
    noalpha = empty * 100 >= n * 99
    if noalpha:
        # No coverage at all: every pixel counts as painted, the same way the
        # capturer treats it.
        for i in range(n):
            a[i * 4 + 3] = 255

    opaque = 0
    minx, miny, maxx, maxy = w, h, -1, -1
    for y in range(h):
        base = y * w
        for x in range(w):
            if a[(base + x) * 4 + 3] < OPAQUE:
                continue
            opaque += 1
            if x < minx:
                minx = x
            if x > maxx:
                maxx = x
            if y < miny:
                miny = y
            if y > maxy:
                maxy = y
    res.update(opaque=opaque, empty=empty, noalpha=noalpha)
    if not opaque:
        res["why"] = "not one opaque pixel in it"
        return res

    bbox_area = (maxx - minx + 1) * (maxy - miny + 1)
    fill = float(opaque) / bbox_area
    size = float(bbox_area) / n
    res.update(bbox=(minx, miny, maxx, maxy),
               size_ratio=round(size, 3), fill_ratio=round(fill, 3))
    if not (size >= SLAB_SIZE_RATIO and fill >= SLAB_FILL_RATIO):
        res["why"] = "an ordinary cursor: thin, so drawn as it is"
        return res

    # The slab colour is the most common colour among the opaque pixels,
    # bucketed so that a soft edge does not split one colour into twenty.
    counts = {}
    for i in range(n):
        if a[i * 4 + 3] < OPAQUE:
            continue
        key = (a[i * 4] >> 3, a[i * 4 + 1] >> 3, a[i * 4 + 2] >> 3)
        counts[key] = counts.get(key, 0) + 1
    if not counts:
        res["why"] = "no colour to remove"
        return res
    key = max(counts, key=counts.get)
    bg = (key[0] << 3, key[1] << 3, key[2] << 3)
    res["bg"] = "#%02X%02X%02X" % bg

    def painted(i):
        if a[i * 4 + 3] < CLEAR:
            return False
        return (abs(a[i * 4] - bg[0]) <= 32 and abs(a[i * 4 + 1] - bg[1]) <= 32
                and abs(a[i * 4 + 2] - bg[2]) <= 32)

    # Flood the slab away, seeded on the slab itself: its rim is a soft shadow,
    # so a flood from the image border would stop on that shadow and remove
    # nothing.
    seen = bytearray(n)
    stack = []

    def seed(i):
        if seen[i] or a[i * 4 + 3] < CLEAR:
            return
        seen[i] = 1
        stack.append(i)

    for x in range(minx, maxx + 1):
        seed(miny * w + x)
        seed(maxy * w + x)
    for y in range(miny, maxy + 1):
        seed(y * w + minx)
        seed(y * w + maxx)

    cleared = 0
    while stack:
        i = stack.pop()
        a[i * 4] = a[i * 4 + 1] = a[i * 4 + 2] = a[i * 4 + 3] = 0
        cleared += 1
        y, x = divmod(i, w)
        if x:
            k = i - 1
            if not seen[k] and painted(k):
                seen[k] = 1
                stack.append(k)
        if x + 1 < w:
            k = i + 1
            if not seen[k] and painted(k):
                seen[k] = 1
                stack.append(k)
        if y:
            k = i - w
            if not seen[k] and painted(k):
                seen[k] = 1
                stack.append(k)
        if y + 1 < h:
            k = i + w
            if not seen[k] and painted(k):
                seen[k] = 1
                stack.append(k)

    if not cleared:
        res["why"] = "the slab is sealed off: nothing to remove"
        return res

    if noalpha:
        # A source without alpha has no coverage either, so the survivors are
        # painted opaque before anything is counted or drawn.
        for i in range(n):
            if not seen[i]:
                a[i * 4 + 3] = 255

    kept = 0
    for i in range(n):
        if a[i * 4 + 3]:
            kept += 1
    res.update(cleared=cleared, kept=kept)
    if kept < 4:
        for i in range(n):
            a[i * 4 + 3] = 0
        res.update(mode=MODE_DROP,
                   why="one solid slab with no glyph in it: not drawn")
        return res

    # A dark slab is an inverting cursor: the screen behind it was inverted, so
    # the glyph has to come out dark to read on the white page it sits on.
    inverted = False
    if bg[0] * 29 + bg[1] * 150 + bg[2] * 77 < 128 * 256:
        inverted = True
        for i in range(n):
            if seen[i] or not a[i * 4 + 3]:
                continue
            a[i * 4] = 255 - a[i * 4]
            a[i * 4 + 1] = 255 - a[i * 4 + 1]
            a[i * 4 + 2] = 255 - a[i * 4 + 2]

    res.update(mode=MODE_FIXED, inverted=inverted,
               why="the slab was removed and the glyph kept")
    if not apply:
        res["pixels"] = a
    return res


def fingerprint(w, h, px):
    """A short string that says "this is the same cursor shape as before".

    Size, coverage in twentieths and how many distinct colours the opaque part
    has: a cursor that keeps its look across sessions keeps its fingerprint,
    while a cursor pack swap, a DPI change or a differently designed pointer
    breaks it and the shape is looked at again.
    """
    n = w * h
    if w <= 0 or h <= 0 or len(px) < n * 4:
        return ""
    empty = 0
    colours = set()
    for i in range(n):
        if px[i * 4 + 3] <= CLEAR:
            empty += 1
            continue
        colours.add((px[i * 4] >> 4, px[i * 4 + 1] >> 4, px[i * 4 + 2] >> 4))
        if len(colours) > 40:
            break
    cover = (n - empty) * 20 // n
    return "%dx%d-%d-%d" % (w, h, cover, min(len(colours), 40))


def summary(res):
    """One line for the log: what was decided and why."""
    mode = res.get("mode", MODE_KEEP)
    if mode == MODE_DROP:
        return "dropped: %s" % res.get("why", "")
    if mode == MODE_FIXED:
        return "slab %s removed (%d of %d px cleared, %d kept%s): %s" % (
            res.get("bg", "?"), res.get("cleared", 0),
            res.get("width", 0) * res.get("height", 0), res.get("kept", 0),
            ", glyph inverted" if res.get("inverted") else "", res.get("why", ""))
    return "kept: %s" % res.get("why", "")