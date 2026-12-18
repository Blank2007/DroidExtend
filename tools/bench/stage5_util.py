"""Shared helpers for the Stage-5 benchmark runner (stdlib only).

Kept free of side effects so the unit tests can import it without a display,
a phone or any child process.
"""
from __future__ import annotations

import hashlib
import json
import os
import time
from datetime import datetime, timezone

SCHEMA_ROUND = "droidextend.bench.stage5.round/1"
SCHEMA_ENV = "droidextend.bench.stage5.env/1"
SCHEMA_COMPARE = "droidextend.bench.stage5.compare/1"
SCHEMA_REPORT = "droidextend.bench.stage5.report/1"
TOOL_VERSION = "1.0.0"
# Revision of derived-field extraction rules (metrics/headline/timing from raw artifacts).
# Bump when a derived value changes meaning; round.json records it as extraction_revision.
EXTRACTION_REVISION = 'stage5-extract-2'


def now_us():
    """Monotonic host clock in microseconds (perf_counter based)."""
    return time.perf_counter_ns() // 1000


def utc_now_iso():
    return datetime.now(timezone.utc).isoformat(timespec="seconds")


def sha256_file(path):
    try:
        h = hashlib.sha256()
        with open(path, "rb") as fh:
            for chunk in iter(lambda: fh.read(1 << 20), b""):
                h.update(chunk)
        return h.hexdigest()
    except OSError:
        return None


def sha256_text(text):
    return hashlib.sha256((text or "").encode("utf-8")).hexdigest()


def canonical_json(obj):
    return json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=True, default=str)


def config_hash(obj):
    return sha256_text(canonical_json(obj))


def ensure_dir(path):
    os.makedirs(path, exist_ok=True)
    return path


def write_json(path, obj):
    path = os.fspath(path)
    parent = os.path.dirname(os.path.abspath(path))
    if parent:
        os.makedirs(parent, exist_ok=True)
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(obj, fh, ensure_ascii=False, indent=2, sort_keys=False, default=str)
        fh.write("\n")
    os.replace(tmp, path)
    return path


def read_json(path):
    with open(path, "r", encoding="utf-8") as fh:
        return json.load(fh)


def rel_or_abs(path, base=None):
    """Store a path relative to base (the repo) when it lives under it."""
    try:
        ap = os.path.abspath(path)
        base = os.path.abspath(base) if base else None
        if base:
            r = os.path.relpath(ap, base)
            if not r.startswith(".."):
                return r.replace("\\", "/")
        return ap
    except (TypeError, ValueError):
        return path


def parse_rect(text):
    """Parse "X,Y,W,H" into a host capture rect dict."""
    parts = [p.strip() for p in str(text).replace(";", ",").split(",") if p.strip() != ""]
    if len(parts) != 4:
        raise ValueError("rect must be X,Y,W,H: %r" % (text,))
    x, y, w, h = (int(p) for p in parts)
    if w <= 0 or h <= 0:
        raise ValueError("rect width/height must be positive: %r" % (text,))
    return {"left": x, "top": y, "width": w, "height": h}


def parse_size(text):
    """Parse "WxH" into (w, h)."""
    s = str(text).lower().replace("×", "x").strip()
    a, sep, b = s.partition("x")
    if not sep:
        raise ValueError("size must be WxH: %r" % (text,))
    w, h = int(a), int(b)
    if w <= 0 or h <= 0:
        raise ValueError("size must be positive: %r" % (text,))
    return w, h


def rect_to_arg(rect):
    return "%d,%d,%d,%d" % (rect["left"], rect["top"], rect["width"], rect["height"])


def clamp_float(v):
    try:
        f = float(v)
    except (TypeError, ValueError):
        return None
    if f != f or f in (float("inf"), float("-inf")):
        return None
    return f


def dedupe_keep_order(items):
    seen = set()
    out = []
    for it in items:
        if it not in seen:
            seen.add(it)
            out.append(it)
    return out
