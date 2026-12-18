"""Trace / stderr / logcat parsing and per-AU interval metrics (stdlib only).

No subprocess and no I/O at import time.  Everything here is pure data
transformation so the synthetic-data unit tests exercise the same code the
runners use.

Host monotonic timestamps are microseconds from perf_counter_ns()//1000.
Rust dx-app trace t_stamp_us / t_us values live in the same kind of clock
(both are process-local monotonic), never wall-clock epoch.
"""
from __future__ import annotations

import bisect
import json
import re

import stats

# frame %d t=%llu fresh=%d enc=%.2f ms %zu B slot=%d wait=%llu timeout=%u
#   period=%llu ahead=%lld ptr=%ld,%ld vis=%d shape=%d %ux%u
_VERBOSE_RE = re.compile(
    r"frame\s+(\d+)\s+t=(\d+)\s+fresh=(\d+)\s+enc=([0-9.]+)\s+ms\s+(\d+)\s+B"
    r"\s+slot=(\d+)\s+wait=(\d+)\s+timeout=(\d+)\s+period=(\d+)\s+ahead=(-?\d+)"
    r"\s+ptr=(-?\d+),(-?\d+)\s+vis=(\d+)\s+shape=(\d+)\s+(\d+)x(\d+)"
)


def parse_verbose_frame(line):
    """Parse one ``DroidCapture --verbose`` frame line; None if not a frame."""
    if not line:
        return None
    m = _VERBOSE_RE.search(str(line).strip())
    if not m:
        return None
    g = m.groups()
    return {
        "frame": int(g[0]), "t_out_us": int(g[1]), "fresh": bool(int(g[2])),
        "enc_ms": float(g[3]), "bytes": int(g[4]), "slot": int(g[5]),
        "wait_us": int(g[6]), "timeout_us": int(g[7]), "period_us": int(g[8]),
        "ahead_us": int(g[9]), "ptr_x": int(g[10]), "ptr_y": int(g[11]),
        "visible": bool(int(g[12])), "shape": int(g[13]),
        "width": int(g[14]), "height": int(g[15]), "raw": str(line).strip(),
    }


def parse_trace_text(text):
    """Parse a JSONL trace written by dx-app (or by the old-arm runner).

    Bad lines are counted, never fatal.  Returns events in file order and a
    kind -> count dict plus the raw summary events (if the trace has them).
    """
    events = []
    bad = 0
    counts = {}
    for raw in (text or "").lstrip("\ufeff").splitlines():
        s = raw.strip()
        if not s:
            continue
        try:
            obj = json.loads(s)
        except (ValueError, TypeError):
            bad += 1
            continue
        if not isinstance(obj, dict):
            bad += 1
            continue
        kind = obj.get("kind") or ("summary" if ("ok" in obj and "frames" in obj) else None)
        if kind and not obj.get("kind"):
            obj = dict(obj)
            obj["kind"] = kind
        events.append(obj)
        if kind:
            counts[kind] = counts.get(kind, 0) + 1
    return {"events": events, "bad_lines": bad, "counts": counts,
            "summaries": [e for e in events if e.get("kind") == "summary"]}


def load_trace(path):
    with open(path, "r", encoding="utf-8", errors="replace") as fh:
        return parse_trace_text(fh.read())


_NATIVE_INT_KEYS = ("repeats_run", "repeats_max", "dropped", "dropped_max")
_NATIVE_FLOAT_KEYS = ("fps", "mbps", "enc_p50_ms", "enc_p90_ms", "enc_max_ms", "acq_gap_p50_ms")
_NATIVE_ALIASES = {
    "fps": ("fps",), "mbps": ("mbps",),
    "enc_p50_ms": ("enc_p50_ms", "enc_p50"),
    "enc_p90_ms": ("enc_p90_ms", "enc_p90"),
    "enc_max_ms": ("enc_max_ms", "enc_max"),
    "acq_gap_p50_ms": ("acq_gap_p50_ms", "acq_gap_p50"),
    "repeats_run": ("repeats_run", "repeats"), "repeats_max": ("repeats_max",),
    "dropped": ("dropped",), "dropped_max": ("dropped_max",),
}


def _num(v, cast):
    if v is None or isinstance(v, bool):
        return None
    try:
        return cast(v)
    except (TypeError, ValueError):
        return None


def normalize_native_perf(obj):
    """Normalise a native perf dict (Rust JSON or old stats dict) to stats keys."""
    if not isinstance(obj, dict):
        return None
    out = {"source": "native"}
    any_field = False
    for key in _NATIVE_FLOAT_KEYS:
        val = None
        for alias in _NATIVE_ALIASES[key]:
            if alias in obj:
                val = _num(obj.get(alias), float)
                break
        out[key] = val
        any_field = any_field or val is not None
    for key in _NATIVE_INT_KEYS:
        val = None
        for alias in _NATIVE_ALIASES[key]:
            if alias in obj:
                val = _num(obj.get(alias), int)
                break
        out[key] = val
        any_field = any_field or val is not None
    if not any_field:
        return None
    if "raw" in obj:
        out["raw"] = obj.get("raw")
    return out


def native_perf_timed(lines):
    """Parse [{"t_recv_us": us, "line": "perf ..."}, ...] -> perf dicts."""
    out = []
    for item in lines or []:
        line = item.get("line") if isinstance(item, dict) else str(item)
        p = stats.parse_native_perf(line)
        if p is None:
            continue
        p = dict(p)
        p["raw"] = str(line).rstrip("\r\n")
        p["t_recv_us"] = item.get("t_recv_us") if isinstance(item, dict) else None
        out.append(p)
    return out


def native_perf_from_trace(events):
    """Extract native_perf windows from trace events with their t_us."""
    out = []
    for ev in events or []:
        if ev.get("kind") != "native_perf":
            continue
        perf = ev.get("perf") if isinstance(ev.get("perf"), dict) else ev
        p = normalize_native_perf(perf)
        if p is None:
            continue
        p["t_us"] = ev.get("t_us")
        out.append(p)
    return out


def parse_logcat_timed(lines):
    """Parse [{"t_recv_us": us, "line": raw}, ...] with arrival timestamps."""
    out = {"perf": [], "events": [], "other": [], "handshake": None}
    for item in lines or []:
        if isinstance(item, str):
            raw, t_recv = item, None
        else:
            raw, t_recv = item.get("line", ""), item.get("t_recv_us")
        r = stats.parse_logcat_line(raw)
        if r["kind"] == "phone_perf":
            entry = dict(r["data"])
            entry["raw"] = r["raw"]
            entry["t_recv_us"] = t_recv
            out["perf"].append(entry)
        elif r["kind"] == "event":
            ev = dict(r["event"])
            ev["raw"] = r["raw"]
            ev["t_recv_us"] = t_recv
            out["events"].append(ev)
            if ev["kind"] == "handshake" and out["handshake"] is None:
                out["handshake"] = ev
        elif (r.get("text") or "").strip():
            out["other"].append(r["raw"])
    return out


def in_window(t_us, start_us, end_us):
    return t_us is not None and start_us is not None and end_us is not None and start_us <= t_us < end_us


def _boundary(rec):
    for key in ("t_boundary_us", "t_recv_us", "t_stamp_us"):
        v = rec.get(key)
        if v is not None:
            return int(v)
    return None


def _brief(s):
    if s is None:
        return None
    return {k: s.get(k) for k in ("n", "mean", "sd", "cv_pct", "min", "p50", "p90", "p99", "max")}


def summarize_values(values):
    """stats.summarize with the full percentile cross-checks (app + NR)."""
    return stats.summarize(values)


def interval_metrics(records, start_us, end_us, bin_s=1.0):
    """Capture FPS/gaps/bytes over [start_us, end_us) in the boundary clock.

    ``records`` are per-access-unit dicts with t_boundary_us (or t_recv_us /
    t_stamp_us), t_stamp_us, bytes, key.  Window filtering uses the boundary
    clock; AU gaps use the host stamp (t_stamp_us), falling back to boundary.
    """
    recs = list(records or [])
    total_bytes = sum(int(r.get("bytes") or 0) for r in recs)
    total_keys = sum(1 for r in recs if r.get("key"))
    sel = [r for r in recs if in_window(_boundary(r), start_us, end_us)]
    sel.sort(key=lambda r: (_boundary(r), r.get("seq", 0)))
    n = len(sel)
    dur_s = max(0.0, (end_us - start_us) / 1e6) if (start_us is not None and end_us is not None) else 0.0
    bytes_m = sum(int(r.get("bytes") or 0) for r in sel)
    keys_m = sum(1 for r in sel if r.get("key"))
    out = {
        "frames_total": len(recs), "bytes_total": total_bytes, "keyframes_total": total_keys,
        "frames_measured": n, "bytes_measured": bytes_m, "keyframes_measured": keys_m,
        "keyframe_ratio": (keys_m / n) if n else None,
        "duration_s": dur_s,
        "window_start_us": start_us, "window_end_us": end_us,
        "fps_overall": (n / dur_s) if dur_s > 0 else None,
        "mbps_mean": (bytes_m * 8.0 / dur_s / 1e6) if dur_s > 0 else None,
        "fps_windows": [], "fps_window_mean": None, "fps_window_min": None,
        "fps_window_max": None, "fps_windows_summary": None,
        "au_gap_ms": None, "au_gap_p50_ms": None, "au_gap_p90_ms": None,
        "au_gap_p99_ms": None, "au_gap_max_ms": None, "au_gap_mean_ms": None,
        "au_bytes": None, "au_bytes_p50": None,
        "same_stamp_fraction": None, "gap_span_fps": None,
        "t_first_boundary_us": None, "t_last_boundary_us": None,
    }
    if not sel:
        return out
    bounds = [_boundary(r) for r in sel]
    out["t_first_boundary_us"] = bounds[0]
    out["t_last_boundary_us"] = bounds[-1]
    if dur_s > 0:
        n_bins = max(1, int(round(dur_s / float(bin_s))))
        fps_windows = []
        for k in range(n_bins):
            lo = start_us + int(round(k * bin_s * 1e6))
            hi = min(end_us, start_us + int(round((k + 1) * bin_s * 1e6)))
            cnt = bisect.bisect_left(bounds, hi) - bisect.bisect_left(bounds, lo)
            w = max(1e-9, (hi - lo) / 1e6)
            fps_windows.append(cnt / w)
        out["fps_windows"] = [round(x, 4) for x in fps_windows]
        fws = stats.summarize(fps_windows)
        out["fps_windows_summary"] = fws
        out["fps_window_mean"] = fws["mean"]
        out["fps_window_min"] = fws["min"]
        out["fps_window_max"] = fws["max"]
    stamps = []
    for r in sel:
        ts = r.get("t_stamp_us")
        if ts is None:
            ts = _boundary(r)
        stamps.append(int(ts))
    gaps = [max(0.0, (stamps[i] - stamps[i - 1]) / 1000.0) for i in range(1, len(stamps))]
    if gaps:
        g = stats.summarize(gaps)
        out["au_gap_ms"] = g
        out["au_gap_p50_ms"] = g["p50"]
        out["au_gap_p90_ms"] = g["p90"]
        out["au_gap_p99_ms"] = g["p99"]
        out["au_gap_max_ms"] = g["max"]
        out["au_gap_mean_ms"] = g["mean"]
        out["same_stamp_fraction"] = sum(1 for x in gaps if x == 0.0) / len(gaps)
    ab = stats.summarize([int(r.get("bytes") or 0) for r in sel])
    out["au_bytes"] = ab
    out["au_bytes_p50"] = ab["p50"]
    span = stamps[-1] - stamps[0]
    if len(stamps) >= 2 and span > 0:
        out["gap_span_fps"] = (len(stamps) - 1) / (span / 1e6)
    return out


def fresh_metrics(records):
    """Fresh/repeat ratios from per-AU fresh flags (None when unavailable)."""
    flags = [bool(r.get("fresh")) for r in records if r.get("fresh") is not None]
    out = {"ratio": None, "fresh_frames": None, "total_pairs": len(flags),
           "repeat_frames": None, "repeats_runs": None, "repeats_max": None,
           "source": None, "note": None}
    if not flags:
        return out
    fresh_n = sum(1 for f in flags if f)
    runs = 0
    run = 0
    maxrun = 0
    repeat_frames = 0
    for f in flags:
        if f:
            run = 0
        else:
            repeat_frames += 1
            run += 1
            if run == 1:
                runs += 1
            maxrun = max(maxrun, run)
    out.update({
        "ratio": fresh_n / len(flags), "fresh_frames": fresh_n, "repeat_frames": repeat_frames,
        "repeats_runs": runs, "repeats_max": maxrun, "total_pairs": len(flags),
    })
    return out


def enc_per_au(records):
    vals = [float(r["enc_ms"]) for r in records if r.get("enc_ms") is not None]
    if not vals:
        return None
    s = stats.summarize(vals)
    s["source"] = "per_au_enc_ms"
    return s


_ALIGNER_MAX_OFFSET_US = 60_000_000


def aligner_offsets(records):
    """Contract §3.4 aligner: offset = min(t_stamp_us - native_t_out_us).

    Pairs whose stamps are more than _ALIGNER_MAX_OFFSET_US apart live in
    different clock domains (e.g. dx-app's relative trace t_stamp_us vs an
    absolute QPC native_t_out_us) and are ignored: the rust trace carries its
    own native_t_enc_done_est_us/native_t_enc_start_est_us for that case.
    """
    pairs = [(int(r["t_stamp_us"]), int(r["native_t_out_us"])) for r in records
             if r.get("t_stamp_us") is not None and r.get("native_t_out_us") is not None]
    pairs = [(ts, to) for ts, to in pairs if abs(ts - to) <= _ALIGNER_MAX_OFFSET_US]
    if not pairs:
        return None
    return min(ts - to for ts, to in pairs)


def apply_native_aligner(records):
    """Fill t_enc_done_est_us / t_enc_start_est_us following contract §3.4.

    Explicit estimates supplied by dx-app trace (native_t_enc_done_est_us /
    native_t_enc_start_est_us) are kept as-is; otherwise the same formula is
    re-derived from t_stamp_us, native_t_out_us and enc_ms.  Returns the offset
    (or None when no paired frame exists).
    """
    offset = aligner_offsets(records)
    for r in records:
        ts = r.get("t_stamp_us")
        if ts is None:
            continue
        done = r.get("native_t_enc_done_est_us")
        start = r.get("native_t_enc_start_est_us")
        if done is None or start is None:
            if r.get("native_t_out_us") is None or offset is None:
                continue
            done = min(int(r["native_t_out_us"]) + offset, int(ts))
            enc_us = int(round(float(r.get("enc_ms") or 0.0) * 1000.0))
            start = done - enc_us
            r["native_t_enc_done_est_us"] = done
            r["native_t_enc_start_est_us"] = start
        r["t_enc_done_est_us"] = int(done)
        r["t_enc_start_est_us"] = int(start)
    return offset


def latency_segments(records, start_us=None, end_us=None):
    """Summaries of the native latency segments over the measured window."""
    sel = records
    if start_us is not None and end_us is not None:
        sel = [r for r in records if in_window(_boundary(r), start_us, end_us)]
    def series(fn):
        vals = []
        for r in sel:
            v = fn(r)
            if v is not None:
                vals.append(float(v))
        return stats.summarize(vals) if vals else None
    out = {
        "stamp_minus_enc_done_ms": series(lambda r: (r["t_stamp_us"] - r["t_enc_done_est_us"]) / 1000.0 if (r.get("t_stamp_us") is not None and r.get("t_enc_done_est_us") is not None) else None),
        "enc_start_to_stamp_ms": series(lambda r: (r["t_stamp_us"] - r["t_enc_start_est_us"]) / 1000.0 if (r.get("t_stamp_us") is not None and r.get("t_enc_start_est_us") is not None) else None),
        "enc_duration_est_ms": series(lambda r: (r["t_enc_done_est_us"] - r["t_enc_start_est_us"]) / 1000.0 if r.get("t_enc_start_est_us") is not None and r.get("t_enc_done_est_us") is not None else None),
    }
    return out


def _event_window(events, start_us, end_us, time_key):
    if start_us is None or end_us is None:
        return list(events or [])
    return [e for e in (events or []) if in_window(e.get(time_key), start_us, end_us)]


def send_metrics(events, start_us=None, end_us=None):
    """"send" trace events -> stamp_to_send_ms, send_us, wire/payload bytes."""
    sends = [e for e in (events or []) if e.get("kind") == "send"]
    sel = _event_window(sends, start_us, end_us, "t_stamp_us")
    s2s = []
    send_us = []
    payload = []
    wire = []
    ok = 0
    for e in sel:
        ts, te = e.get("t_stamp_us"), e.get("t_send_us")
        if ts is not None and te is not None:
            s2s.append((te - ts) / 1000.0)
        if e.get("send_us") is not None:
            send_us.append(float(e["send_us"]) / 1000.0)
        if e.get("payload_bytes") is not None:
            payload.append(float(e["payload_bytes"]))
        if e.get("wire_bytes") is not None:
            wire.append(float(e["wire_bytes"]))
        if e.get("ok"):
            ok += 1
    out = {
        "count": len(sends), "window_count": len(sel), "ok_count": ok,
        "stamp_to_send_ms": stats.summarize(s2s) if s2s else None,
        "send_call_ms": stats.summarize(send_us) if send_us else None,
        "payload_bytes_sum": sum(payload) if payload else None,
        "wire_bytes_sum": sum(wire) if wire else None,
        "window_start_us": start_us, "window_end_us": end_us,
    }
    return out


def summarize_phone(perf, events=None, dxu1=None):
    """Phone-side perf windows + event counts (stats.summarize_events).

    ``perf`` are stats.parse_phone_perf dicts (optionally with t_recv_us)
    already restricted to the measurement window.  ``dxu1`` are optional
    stats.parse_dxu1 dicts (shown fps is only reported in that uplink, which
    the host logs; plain logcat has stream fps only).
    """
    perf = list(perf or [])
    events = list(events or [])
    dxu1 = list(dxu1 or [])
    fields = ("fps", "mbps", "latency_p50_ms", "latency_p90_ms", "latency_max_ms",
              "net_ms", "iq_ms", "codec_ms", "dec_ms", "samples")
    out = {"windows": len(perf), "fields": {}, "na_counts": {}, "dropped_out_delta": None, "skipped_delta": None,
           "dropped_out_last": None, "skipped_last": None, "dropped_flag_windows": 0}
    # The Android client uses negative sentinels (-1) for "not available yet"
    # (e.g. latency_p90 before the decoder has enough samples, or net/iq/codec/dec
    # when the uplink is absent).  They are counters of N/A windows, not values.
    for f in fields:
        raw = [float(p[f]) for p in perf if p.get(f) is not None]
        vals = [v for v in raw if v >= 0]
        if len(vals) != len(raw):
            out["na_counts"][f] = len(raw) - len(vals)
        out["fields"][f] = stats.summarize(vals) if vals else None
    for f in ("dropped_out", "skipped"):
        vals = [int(p[f]) for p in perf if p.get(f) is not None]
        if vals:
            delta = vals[-1] - vals[0] if all(b >= a for a, b in zip(vals, vals[1:])) else vals[-1]
            out[f + "_delta"] = delta
            out[f + "_last"] = vals[-1]
    out["dropped_flag_windows"] = sum(1 for p in perf if p.get("dropped_flag"))
    # StreamClient "perf fps=" is st.streamFps: the phone-reported received
    # stream fps.  Shown fps only exists in the DXU1 uplink (host-side log).
    fps_s = out["fields"].get("fps")
    out["recv_fps_mean"] = fps_s["mean"] if fps_s else None
    out["recv_fps_median"] = fps_s["p50"] if fps_s else None
    shown = [float(d["shown_fps"]) for d in dxu1 if isinstance(d, dict) and d.get("shown_fps") is not None]
    dxrecv = [float(d["recv_fps"]) for d in dxu1 if isinstance(d, dict) and d.get("recv_fps") is not None]
    dxlat = [float(d["latency_ms"]) for d in dxu1 if isinstance(d, dict) and d.get("latency_ms") is not None]
    out["dxu1_windows"] = len(shown)
    out["shown_fps_mean"] = (sum(shown) / len(shown)) if shown else None
    out["shown_fps_median"] = stats.summarize(shown)["p50"] if shown else None
    out["dxu1_recv_fps_mean"] = (sum(dxrecv) / len(dxrecv)) if dxrecv else None
    out["dxu1_latency_ms_median"] = stats.summarize(dxlat)["p50"] if dxlat else None
    out["events"] = stats.summarize_events(events)
    counts = out["events"].get("counts") or {}
    out["clock_resync_count"] = int(counts.get("clock_resync", 0))
    out["clock_fix_count"] = int(counts.get("clock_fix", 0) + counts.get("clock_fix_early", 0))
    return out
