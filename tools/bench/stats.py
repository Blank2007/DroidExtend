"""Pure statistics, log parsers and A/A helpers for the stage-0 benchmark.

This module has no I/O and imports nothing from ``host/``; it is covered by
``tests/test_bench_stats.py``.  Everything here follows the measurement
definitions in ``docs/阶段0-性能基线与测试计划.md`` (English:
``docs/STAGE0_BENCH_PLAN.en.md``).

Key definitions
---------------
* App-aligned percentile: ``sorted[round_half_up((n-1)*p/100)]``, mirroring
  ``VideoDecoder.percentileMs`` (Java ``Math.round``).  A nearest-rank
  percentile is reported alongside for cross-checking.
* ``summarize`` reports n / mean / sample SD / CV / min / max / range /
  p50 / p90 / p99 plus nearest-rank p50 / p90 / p99.
* ``compare_groups`` reports a bootstrap 95% CI, Wilcoxon signed-rank (paired)
  or Mann-Whitney U (unpaired), Hodges-Lehmann estimate, rank-biserial effect
  size, and compares the point estimate with an MDE.
* Existing phone instrumentation emits ``latency_p50_ms`` / ``latency_p90_ms``
  / ``latency_max_ms`` per report and a 2 s DXU1 uplink carrying the 256-frame
  ring p50; it does not emit raw per-frame latencies, so P0 reports the
  run-level p50 (median of 2 s DXU1 p50 reports), p90 (median of logcat
  window p90 reports) and max (max of window max), and leaves p99 as None
  with an explicit gap annotation.  See the plan document.
"""
from __future__ import annotations

import math
import random
import re
import statistics

__all__ = [
    "parse_phone_perf", "parse_native_perf", "parse_perf_line",
    "parse_host_stats_line", "parse_dxu1", "parse_event", "strip_logcat_prefix",
    "parse_logcat_line", "parse_logcat", "parse_native_stderr",
    "parse_host_log", "classify_event_kind",
    "round_half_up", "percentile_app", "percentile_nearest_rank",
    "percentile_floor", "summarize", "noise_floor", "bootstrap_ci",
    "paired_bootstrap_ci", "bootstrap_diff_ci", "wilcoxon_signed_rank",
    "mann_whitney_u", "hodges_lehmann_paired", "hodges_lehmann_shift",
    "compare_groups", "build_run_metrics", "headline_metrics", "summarize_events",
    "TOURNAMENT_METRICS" if False else "AA_DEFAULT_METRICS", "AA_MDE_FLOORS",
    "INVALID_EVENT_KINDS", "WARN_EVENT_KINDS", "HARD_EVENT_KINDS", "SOFT_EVENT_KINDS",
]

_NUM = r"[-+]?\d+(?:\.\d+)?"

# --------------------------------------------------------------------- parsers

_PHONE_PERF_RE = re.compile(
    r"perf\s+fps=(?P<fps>{n})\s+mbps=(?P<mbps>{n})\s+"
    r"latency_p50_ms=(?P<latency_p50_ms>{n})\s+"
    r"latency_p90_ms=(?P<latency_p90_ms>{n})\s+"
    r"latency_max_ms=(?P<latency_max_ms>{n})\s+"
    r"dropped_out=(?P<dropped_out>\d+)\s+skipped=(?P<skipped>\d+)\s+"
    r"net_ms=(?P<net_ms>{n})\s+dec_ms=(?P<dec_ms>{n})\s+"
    r"iq_ms=(?P<iq_ms>{n})\s+codec_ms=(?P<codec_ms>{n})\s+"
    r"samples=(?P<samples>\d+)(?P<tail>.*)$".format(n=_NUM)
)

_NATIVE_PERF_RE = re.compile(
    r"perf\s+fps=(?P<fps>{n})\s+mbps=(?P<mbps>{n})\s+"
    r"enc_p50=(?P<enc_p50>{n})\s+enc_p90=(?P<enc_p90>{n})\s+"
    r"enc_max=(?P<enc_max>{n})\s+acq_gap_p50=(?P<acq_gap_p50>{n})\s+"
    r"repeats=(?P<repeats_run>\d+)\((?P<repeats_max>\d+)\)\s+"
    r"dropped=(?P<dropped>\d+)\((?P<dropped_max>\d+)\)".format(n=_NUM)
)

_HOST_STATS_RE = re.compile(
    r"采集\s+(?P<capture_fps>\d+(?:\.\d+)?)\s+fps\s*[·•]\s*"
    r"发送\s+(?P<send_mbps>\d+(?:\.\d+)?)\s+Mbps"
    r"(?:\s*[·•]\s*手机\s*收\s+(?P<recv_fps>\d+)\s*fps\s*/\s*显示\s+(?P<shown_fps>\d+)\s*fps\s*[·•]\s*(?P<latency_ms>\d+)\s*ms)?"
)

_LOGCAT_THREADTIME_RE = re.compile(
    r"^\d{2}-\d{2}\s+\d{2}:\d{2}:\d{2}\.\d+\s+(?:\d+\s+\d+\s+)?[VDIWEF]\s+DroidExtend\s*:\s?(?P<msg>.*)$"
)
_LOGCAT_TIME_RE = re.compile(
    r"^\d{2}-\d{2}\s+\d{2}:\d{2}:\d{2}\.\d+\s+DroidExtend\s*:\s?(?P<msg>.*)$"
)
_LOGCAT_BRIEF_RE = re.compile(
    r"^[VDIWEF]/DroidExtend\s*\(\s*\d+\s*\)\s*:\s?(?P<msg>.*)$"
)

_EVENT_PATTERNS = [
    ("clock_fix_early", re.compile(r"clock fix \(early\)")),
    ("clock_fix", re.compile(r"clock fix(?! \(early\))")),
    ("clock_resync", re.compile(r"clock resync")),
    ("behind", re.compile(r"\bbehind \(")),
    ("first_frame", re.compile(r"first frame rendered")),
    ("input_queue_full", re.compile(r"decoder input queue full")),
    ("no_surface", re.compile(r"no surface yet")),
    ("no_sps_pps", re.compile(r"first access unit has no SPS/PPS")),
    ("decoder_configure_failed", re.compile(r"decoder configure FAILED")),
    ("decoder_configured", re.compile(r"decoder configured\b")),
    ("decoder_candidates", re.compile(r"decoder candidates:")),
    ("decoder_hw", re.compile(r"decoder uses hardware codec")),
    ("decoder_output_format", re.compile(r"decoder output format:")),
]

# Event taxonomy for P0 Python baseline rounds.
#
# HARD events (behind, clock_fix, clock_fix_early) and the fatal decoder/surface
# events invalidate a P0 round.  clock_resync is a known Python 2.4.9 baseline
# behaviour: StreamClient DRIFT_MIN_US=50 fires and the clocks are corrected
# within +/-1.5 ms.  It is therefore a SOFT event: counted in soft_counts /
# soft_event_count and in round/summary baseline_tolerated, but it does not
# invalidate the round.  Rust acceptance targets remain zero resync/clock
# fixes/behind/skipping.  input_queue_full is a warning (can be benign);
# dropped_out / skipped are checked from the perf counters by the runner.
HARD_EVENT_KINDS = frozenset({"behind", "clock_fix", "clock_fix_early"})
SOFT_EVENT_KINDS = frozenset({"clock_resync"})
INVALID_EVENT_KINDS = frozenset(HARD_EVENT_KINDS | {"no_surface", "no_sps_pps",
                                                     "decoder_configure_failed"})
WARN_EVENT_KINDS = frozenset({"input_queue_full"})

AA_DEFAULT_METRICS = [
    "old_latency_p50_ms", "old_latency_p90_ms", "old_latency_max_ms",
    "capture_fps_mean", "client_recv_fps_mean", "client_shown_fps_mean",
    "host_mbps_mean",
]
AA_MDE_FLOORS = {
    "old_latency_p50_ms": 1.0, "old_latency_p90_ms": 1.0,
    "old_latency_max_ms": 1.0, "codec_ms_median": 1.0,
    "iq_ms_median": 1.0, "net_ms_median": 1.0, "dec_ms_median": 1.0,
}


def _f(m, key):
    return float(m.group(key))


def _i(m, key):
    return int(m.group(key))


def _strip_newline(line):
    return (line or "").rstrip("\r\n")


def parse_phone_perf(line):
    """Parse one Android ``perf fps=... latency_p50_ms=...`` line, or None.

    Mirrors ``StreamClient.java`` (perf line) field names.  The optional
    ``(dropped decoded frames)`` suffix is recorded as ``dropped_flag``.
    """
    if not line:
        return None
    m = _PHONE_PERF_RE.search(_strip_newline(line))
    if not m:
        return None
    tail = (m.group("tail") or "").lower()
    return {
        "source": "phone",
        "fps": _f(m, "fps"), "mbps": _f(m, "mbps"),
        "latency_p50_ms": _f(m, "latency_p50_ms"),
        "latency_p90_ms": _f(m, "latency_p90_ms"),
        "latency_max_ms": _f(m, "latency_max_ms"),
        "dropped_out": _i(m, "dropped_out"), "skipped": _i(m, "skipped"),
        "net_ms": _f(m, "net_ms"), "dec_ms": _f(m, "dec_ms"),
        "iq_ms": _f(m, "iq_ms"), "codec_ms": _f(m, "codec_ms"),
        "samples": _i(m, "samples"),
        "dropped_flag": "dropped decoded frames" in tail,
    }


def parse_native_perf(line):
    """Parse one ``DroidCapture`` stderr perf line, or None.

    Mirrors ``tools/native/DroidCapture.cpp`` (5 s window):
    ``perf fps= mbps= enc_p50= enc_p90= enc_max= acq_gap_p50= repeats=r(m)
    dropped=x(y)``.  Keys are normalised to milliseconds where applicable.
    """
    if not line:
        return None
    m = _NATIVE_PERF_RE.search(_strip_newline(line))
    if not m:
        return None
    return {
        "source": "native",
        "fps": _f(m, "fps"), "mbps": _f(m, "mbps"),
        "enc_p50_ms": _f(m, "enc_p50"), "enc_p90_ms": _f(m, "enc_p90"),
        "enc_max_ms": _f(m, "enc_max"), "acq_gap_p50_ms": _f(m, "acq_gap_p50"),
        "repeats_run": _i(m, "repeats_run"), "repeats_max": _i(m, "repeats_max"),
        "dropped": _i(m, "dropped"), "dropped_max": _i(m, "dropped_max"),
    }


def parse_perf_line(line):
    """Parse whichever perf format the line carries (phone first, then native)."""
    p = parse_phone_perf(line)
    if p is not None:
        return p
    return parse_native_perf(line)


def parse_host_stats_line(line):
    """Parse the host Session STATS log line written by ``Session._stat_line``.

    Format (Chinese UI/log wording, see host/session.py:_stat_line):
    ``采集 120 fps · 发送 41.2 Mbps · 手机 收 118 fps / 显示 119 fps · 16 ms``.
    When the phone has not reported recently the trailing phone part is
    absent; then ``phone_reported`` is False and the phone fields are None.
    """
    if not line or "采集" not in line:
        return None
    m = _HOST_STATS_RE.search(line)
    if not m:
        return None
    out = {
        "capture_fps": float(m.group("capture_fps")),
        "send_mbps": float(m.group("send_mbps")),
        "recv_fps": None, "shown_fps": None, "latency_ms": None,
        "phone_reported": False,
    }
    if m.group("recv_fps") is not None:
        out.update({
            "recv_fps": int(m.group("recv_fps")),
            "shown_fps": int(m.group("shown_fps")),
            "latency_ms": int(m.group("latency_ms")),
            "phone_reported": True,
        })
    return out


def parse_dxu1(line):
    """Parse the phone uplink ``DXU1 <recv_fps> <shown_fps> <kbps> <lat>``.

    Mirrors ``StreamServer._parse_stats`` (host/server.py): four non-negative
    numbers after ``DXU1``; values are converted with int(float(...)).
    """
    if isinstance(line, bytes):
        line = line.decode("utf-8", "replace")
    if not line:
        return None
    m = re.search(r"DXU1\s+(\S+)\s+(\S+)\s+(\S+)\s+(\S+)", line)
    if not m:
        return None
    try:
        recv, shown, kbps, lat = [int(float(x)) for x in m.groups()]
    except (TypeError, ValueError):
        return None
    if recv < 0 or shown < 0 or kbps < 0 or lat < 0:
        return None
    return {"recv_fps": recv, "shown_fps": shown, "kbps": kbps, "latency_ms": lat}


def strip_logcat_prefix(line):
    """Return the message part of a logcat line (threadtime/time/brief)."""
    s = _strip_newline(line)
    for rx in (_LOGCAT_THREADTIME_RE, _LOGCAT_TIME_RE, _LOGCAT_BRIEF_RE):
        m = rx.match(s)
        if m:
            return m.group("msg")
    if "DroidExtend:" in s:
        return s.split("DroidExtend:", 1)[1].lstrip()
    return s


def parse_event(line):
    """Classify one DroidExtend log message/event line, or return None.

    Known kinds come from VideoDecoder.java / StreamClient.java event log
    messages (see the plan document for the exact source references).
    """
    text = strip_logcat_prefix(line)
    if not text:
        return None
    # 2.4.9 StreamClient.java:346 logs "... skew=<us>us note=<note>"; older
    # captures omitted the "us" suffix, so accept both forms.
    m = re.search(r"handshake\s+(\d+)x(\d+)@(\d+)\s+skew=(-?\d+)(?:us)?(?:\s+note=(.*))?$",
                  text)
    if m:
        return {"kind": "handshake", "width": int(m.group(1)),
                "height": int(m.group(2)), "fps": int(m.group(3)),
                "skew_us": int(m.group(4)), "note": (m.group(5) or "").strip(),
                "text": text}
    for kind, rx in _EVENT_PATTERNS:
        if rx.search(text):
            out = {"kind": kind, "text": text}
            if kind == "behind":
                bm = re.search(r"behind \(([^)]*)\)", text)
                if bm:
                    out["reason"] = bm.group(1)
            return out
    return None


def classify_event_kind(text_or_event):
    """Return the event kind for a raw line or an event dict."""
    if isinstance(text_or_event, dict):
        if text_or_event.get("kind"):
            return text_or_event["kind"]
        text_or_event = text_or_event.get("text") or text_or_event.get("raw") or ""
    ev = parse_event(str(text_or_event))
    return ev["kind"] if ev else None


def parse_logcat_line(line):
    """Classify one logcat line as phone perf, event, or other."""
    text = strip_logcat_prefix(line)
    p = parse_phone_perf(text)
    if p is not None:
        return {"kind": "phone_perf", "data": p, "text": text, "raw": _strip_newline(line)}
    ev = parse_event(text)
    if ev is not None:
        ev = dict(ev)
        ev["raw"] = _strip_newline(line)
        return {"kind": "event", "event": ev, "text": text, "raw": _strip_newline(line)}
    return {"kind": "other", "text": text, "raw": _strip_newline(line)}


def parse_logcat(text):
    """Parse DroidExtend logcat text into perf lines, events and handshake."""
    out = {"perf": [], "events": [], "other": [], "handshake": None}
    for raw in (text or "").splitlines():
        r = parse_logcat_line(raw)
        if r["kind"] == "phone_perf":
            entry = dict(r["data"])
            entry["raw"] = r["raw"]
            out["perf"].append(entry)
        elif r["kind"] == "event":
            ev = dict(r["event"])
            ev["raw"] = r["raw"]
            out["events"].append(ev)
            if ev["kind"] == "handshake" and out["handshake"] is None:
                out["handshake"] = ev
        elif r["text"].strip():
            out["other"].append(r["raw"])
    return out


def parse_native_stderr(text):
    """Extract DroidCapture perf windows from its raw stderr text."""
    out = {"perf": [], "other": []}
    for raw in (text or "").splitlines():
        p = parse_native_perf(raw)
        if p is not None:
            entry = dict(p)
            entry["raw"] = raw
            out["perf"].append(entry)
        elif raw.strip():
            out["other"].append(raw)
    return out


def parse_host_log(text):
    """Extract host Session STATS lines from a captured host log."""
    out = []
    for raw in (text or "").splitlines():
        d = parse_host_stats_line(raw)
        if d is not None:
            d = dict(d)
            d["raw"] = raw
            out.append(d)
    return out


# ------------------------------------------------------------------ statistics

def _clean(values):
    out = []
    for v in values or []:
        if v is None:
            continue
        try:
            f = float(v)
        except (TypeError, ValueError):
            continue
        if math.isfinite(f):
            out.append(f)
    return out


def round_half_up(x):
    """Java ``Math.round`` semantics for non-negative doubles: floor(x + 0.5)."""
    return int(math.floor(float(x) + 0.5))


def percentile_app(values, p):
    """App-aligned percentile: sorted[round((n-1)*p/100)], Java rounding.

    Matches ``VideoDecoder.percentileMs``: Java ``Math.round`` is
    floor(x + 0.5), not Python's banker's rounding.  Returns None for empty.
    """
    vals = sorted(_clean(values))
    n = len(vals)
    if n == 0:
        return None
    p = max(0.0, min(100.0, float(p)))
    idx = int(math.floor((n - 1) * p / 100.0 + 0.5))
    idx = max(0, min(n - 1, idx))
    return vals[idx]


def percentile_nearest_rank(values, p):
    """Nearest-rank percentile: sorted[ceil(p/100*n)-1] (1-based rank)."""
    vals = sorted(_clean(values))
    n = len(vals)
    if n == 0:
        return None
    p = max(0.0, min(100.0, float(p)))
    if p <= 0:
        return vals[0]
    rank = int(math.ceil(p / 100.0 * n))
    rank = max(1, min(n, rank))
    return vals[rank - 1]


def percentile_floor(values, p):
    """Floor-index percentile, the method DroidCapture.cpp uses for its windows."""
    vals = sorted(_clean(values))
    n = len(vals)
    if n == 0:
        return None
    p = max(0.0, min(100.0, float(p)))
    idx = int(math.floor((n - 1) * p / 100.0))
    idx = max(0, min(n - 1, idx))
    return vals[idx]


def summarize(values):
    """Return n / mean / sample SD / CV / range / percentiles for values.

    p50/p90/p99 use the app-aligned rounding method; ``*_nr`` are the
    nearest-rank cross-checks.  SD is the sample standard deviation (n-1),
    None for n < 2.  CV is SD/mean (None when mean is 0 or undefined).
    """
    vals = sorted(_clean(values))
    n = len(vals)
    if n == 0:
        return {
            "n": 0, "mean": None, "sd": None, "cv": None, "cv_pct": None,
            "min": None, "max": None, "range": None,
            "p50": None, "p90": None, "p99": None,
            "p50_nr": None, "p90_nr": None, "p99_nr": None,
        }
    mean = sum(vals) / n
    sd = statistics.stdev(vals) if n >= 2 else None
    cv = (sd / mean) if (sd is not None and mean != 0) else None
    return {
        "n": n,
        "mean": mean,
        "sd": sd,
        "cv": cv,
        "cv_pct": (cv * 100.0) if cv is not None else None,
        "min": vals[0],
        "max": vals[-1],
        "range": vals[-1] - vals[0],
        "p50": percentile_app(vals, 50),
        "p90": percentile_app(vals, 90),
        "p99": percentile_app(vals, 99),
        "p50_nr": percentile_nearest_rank(vals, 50),
        "p90_nr": percentile_nearest_rank(vals, 90),
        "p99_nr": percentile_nearest_rank(vals, 99),
    }


def noise_floor(values, mde_floor=1.0):
    """A/A noise floor: run-to-run SD, CV, range and MDE = max(2*SD, floor).

    ``mde_floor`` is 1.0 ms for latency metrics (audit section 10.5).  Pass
    0.0 for non-latency metrics.  Returns the summarize() fields plus MDE.
    """
    s = summarize(values)
    sd = s["sd"]
    floor = float(mde_floor) if mde_floor is not None else 0.0
    mde = max(2.0 * sd, floor) if sd is not None else floor
    out = dict(s)
    out.update({
        "mde": mde, "mde_floor": floor,
        "mde_rule": "max(2 * sample_SD, mde_floor)",
        "sd_method": "sample (n-1)",
    })
    return out


def _stat(vals, stat):
    if not vals:
        return None
    if stat == "mean":
        return sum(vals) / len(vals)
    if stat == "median":
        return statistics.median(vals)
    if stat == "p50":
        return percentile_app(vals, 50)
    if stat == "p90":
        return percentile_app(vals, 90)
    if stat == "p99":
        return percentile_app(vals, 99)
    raise ValueError("unknown statistic: %r" % (stat,))


def _quantile_linear(sorted_vals, q):
    if not sorted_vals:
        return None
    if len(sorted_vals) == 1:
        return sorted_vals[0]
    pos = max(0.0, min(1.0, q)) * (len(sorted_vals) - 1)
    lo = int(math.floor(pos))
    hi = min(len(sorted_vals) - 1, lo + 1)
    frac = pos - lo
    return sorted_vals[lo] * (1.0 - frac) + sorted_vals[hi] * frac


def bootstrap_ci(values, stat="median", n_boot=10000, ci=0.95, seed=0):
    """Bootstrap percentile CI for one sample (mean or median)."""
    vals = _clean(values)
    if not vals:
        return None
    n = len(vals)
    rng = random.Random(int(seed))
    boots = []
    for _ in range(max(1, int(n_boot))):
        sample = [vals[rng.randrange(n)] for _ in range(n)]
        boots.append(_stat(sample, stat))
    boots.sort()
    alpha = (1.0 - float(ci)) / 2.0
    return {
        "point": _stat(vals, stat),
        "lo": _quantile_linear(boots, alpha),
        "hi": _quantile_linear(boots, 1.0 - alpha),
        "ci": float(ci), "stat": stat, "n": n,
        "n_boot": int(n_boot), "seed": int(seed),
        "method": "percentile bootstrap of resampled values",
    }


def paired_bootstrap_ci(a, b, stat="median", n_boot=10000, ci=0.95, seed=0):
    """Bootstrap CI for paired difference a-b; resamples pairs (same rounds)."""
    aa = _clean(a)
    bb = _clean(b)
    if len(aa) != len(bb):
        raise ValueError("paired bootstrap needs equal-length samples: %d vs %d"
                         % (len(aa), len(bb)))
    if not aa:
        return None
    diffs = [x - y for x, y in zip(aa, bb)]
    n = len(diffs)
    rng = random.Random(int(seed))
    boots = []
    for _ in range(max(1, int(n_boot))):
        sample = [diffs[rng.randrange(n)] for _ in range(n)]
        boots.append(_stat(sample, stat))
    boots.sort()
    alpha = (1.0 - float(ci)) / 2.0
    return {
        "point": _stat(diffs, stat),
        "lo": _quantile_linear(boots, alpha),
        "hi": _quantile_linear(boots, 1.0 - alpha),
        "ci": float(ci), "stat": stat, "n": n,
        "n_boot": int(n_boot), "seed": int(seed),
        "method": "paired percentile bootstrap of resampled a-b differences",
    }


def bootstrap_diff_ci(a, b, stat="median", n_boot=10000, ci=0.95, seed=0):
    """Bootstrap CI for unpaired difference a-b (independent resampling)."""
    aa = _clean(a)
    bb = _clean(b)
    if not aa or not bb:
        return None
    rng = random.Random(int(seed))
    boots = []
    for _ in range(max(1, int(n_boot))):
        sa = [aa[rng.randrange(len(aa))] for _ in range(len(aa))]
        sb = [bb[rng.randrange(len(bb))] for _ in range(len(bb))]
        boots.append(_stat(sa, stat) - _stat(sb, stat))
    boots.sort()
    alpha = (1.0 - float(ci)) / 2.0
    return {
        "point": _stat(aa, stat) - _stat(bb, stat),
        "lo": _quantile_linear(boots, alpha),
        "hi": _quantile_linear(boots, 1.0 - alpha),
        "ci": float(ci), "stat": stat, "n_a": len(aa), "n_b": len(bb),
        "n_boot": int(n_boot), "seed": int(seed),
        "method": "unpaired percentile bootstrap of resampled a-b differences",
    }


def _average_ranks(vals):
    order = sorted(range(len(vals)), key=lambda i: vals[i])
    ranks = [0.0] * len(vals)
    ties = []
    i = 0
    while i < len(order):
        j = i
        while j + 1 < len(order) and vals[order[j + 1]] == vals[order[i]]:
            j += 1
        avg = (i + 1 + j + 1) / 2.0
        for k in range(i, j + 1):
            ranks[order[k]] = avg
        if j > i:
            ties.append(j - i + 1)
        i = j + 1
    return ranks, ties


def wilcoxon_signed_rank(diffs, exact_max_n=12):
    """Two-sided Wilcoxon signed-rank test on paired differences.

    Zero differences are dropped (Wilcoxon convention).  Exact enumeration
    is used for n <= exact_max_n when there are no ties; otherwise a normal
    approximation with continuity correction is used (ties correction is
    applied to the variance).  Returns statistic = min(W+, W-), p_value.
    """
    ds = [float(d) for d in _clean(diffs) if float(d) != 0.0]
    n = len(ds)
    if n == 0:
        return {"name": "wilcoxon_signed_rank", "n": 0, "w_plus": 0.0,
                "w_minus": 0.0, "statistic": 0.0, "p_value": 1.0,
                "method": "no non-zero differences"}
    ranks, ties = _average_ranks([abs(d) for d in ds])
    w_plus = sum(r for d, r in zip(ds, ranks) if d > 0)
    w_minus = sum(r for d, r in zip(ds, ranks) if d < 0)
    stat = min(w_plus, w_minus)
    if n <= exact_max_n and not ties:
        total = 0
        hit = 0
        # enumerate all 2^n sign patterns; W+ takes a subset sum of ranks
        for mask in range(1 << n):
            s = 0.0
            for i in range(n):
                if mask & (1 << i):
                    s += ranks[i]
            total += 1
            if min(s, sum(ranks) - s) <= stat + 1e-9:
                hit += 1
        p = min(1.0, hit / float(total))
        return {"name": "wilcoxon_signed_rank", "n": n, "w_plus": w_plus,
                "w_minus": w_minus, "statistic": stat, "p_value": p,
                "method": "exact"}
    mean = n * (n + 1) / 4.0
    var = n * (n + 1) * (2 * n + 1) / 24.0
    if ties:
        var -= sum(t * (t * t - 1) for t in ties) / 48.0
    sd = math.sqrt(max(var, 1e-12))
    z = (abs(w_plus - mean) - 0.5) / sd
    if z < 0:
        z = 0.0
    p = min(1.0, 2.0 * (1.0 - statistics.NormalDist().cdf(z)))
    return {"name": "wilcoxon_signed_rank", "n": n, "w_plus": w_plus,
            "w_minus": w_minus, "statistic": stat, "p_value": p,
            "z": z, "method": "normal_approx"}


def mann_whitney_u(a, b):
    """Two-sided Mann-Whitney U test (normal approximation, tie-corrected)."""
    aa = _clean(a)
    bb = _clean(b)
    n1, n2 = len(aa), len(bb)
    if n1 == 0 or n2 == 0:
        return {"name": "mann_whitney_u", "n1": n1, "n2": n2,
                "u1": 0.0, "u2": 0.0, "u": 0.0, "p_value": 1.0,
                "method": "empty sample"}
    combined = aa + bb
    ranks, ties = _average_ranks(combined)
    r1 = sum(ranks[:n1])
    u1 = r1 - n1 * (n1 + 1) / 2.0
    u2 = n1 * n2 - u1
    u = min(u1, u2)
    n = n1 + n2
    mean = n1 * n2 / 2.0
    var = n1 * n2 / 12.0 * ((n + 1) - sum(t * (t * t - 1) for t in ties) / (n * (n - 1)))
    sd = math.sqrt(max(var, 1e-12))
    z = (abs(u - mean) - 0.5) / sd
    if z < 0:
        z = 0.0
    p = min(1.0, 2.0 * (1.0 - statistics.NormalDist().cdf(z)))
    return {"name": "mann_whitney_u", "n1": n1, "n2": n2,
            "u1": u1, "u2": u2, "u": u, "z": z, "p_value": p,
            "method": "normal_approx"}


def hodges_lehmann_paired(a, b):
    """Hodges-Lehmann paired estimate (median Walsh average of differences)."""
    aa = _clean(a)
    bb = _clean(b)
    if len(aa) != len(bb):
        raise ValueError("paired HL needs equal-length samples")
    diffs = [x - y for x, y in zip(aa, bb)]
    n = len(diffs)
    if n == 0:
        return {"estimate": None, "median_diff": None, "walsh_n": 0, "n": 0}
    walsh = []
    for i in range(n):
        for j in range(i, n):
            walsh.append((diffs[i] + diffs[j]) / 2.0)
    return {"estimate": statistics.median(walsh),
            "median_diff": statistics.median(diffs),
            "walsh_n": len(walsh), "n": n}


def hodges_lehmann_shift(a, b):
    """Two-sample Hodges-Lehmann shift: median of all a_i - b_j differences."""
    aa = _clean(a)
    bb = _clean(b)
    if not aa or not bb:
        return {"estimate": None, "n_pairs": 0, "n_a": len(aa), "n_b": len(bb)}
    diffs = [x - y for x in aa for y in bb]
    return {"estimate": statistics.median(diffs), "n_pairs": len(diffs),
            "n_a": len(aa), "n_b": len(bb)}


def compare_groups(a, b, paired=True, stat="median", n_boot=10000, ci=0.95,
                   seed=0, mde=None, lower_is_better=True, metric=None):
    """Compare group A against group B (difference = A - B).

    A is the candidate/current build, B the reference/baseline (or the two
    A/A groups; both are labelled explicitly).  For paired data (same round
    order/day) differences are round-wise and the paired tests are used;
    otherwise the unpaired variants are used.  ``decision`` is only
    ``regression`` or ``improvement`` when the 95% CI excludes 0 AND the
    absolute point estimate exceeds ``mde``; the audit forbids claiming a
    regression on a CI alone.  ``mde`` may be None (then only the CI rule is
    reported; decision is ``inconclusive`` unless CI excludes zero).
    """
    aa = _clean(a)
    bb = _clean(b)
    if paired and len(aa) != len(bb):
        raise ValueError("paired comparison needs equal lengths: %d vs %d"
                         % (len(aa), len(bb)))
    if not aa or not bb:
        return {"metric": metric, "paired": bool(paired), "a_n": len(aa),
                "b_n": len(bb), "a": summarize(aa), "b": summarize(bb),
                "diff": None, "ci95": None, "p_value": None,
                "decision": "insufficient_data", "ci_excludes_zero": False,
                "exceeds_mde": False, "mde": mde}
    if paired:
        diffs = [x - y for x, y in zip(aa, bb)]
        point = _stat(diffs, stat)
        boot = paired_bootstrap_ci(aa, bb, stat=stat, n_boot=n_boot, ci=ci, seed=seed)
        test = wilcoxon_signed_rank(diffs)
        hl = hodges_lehmann_paired(aa, bb)
        wp, wm = test.get("w_plus", 0.0), test.get("w_minus", 0.0)
        denom = wp + wm
        effect = ((wp - wm) / denom) if denom else 0.0
        effect_name = "matched-pairs rank-biserial (W+ - W-)/(W+ + W-)"
    else:
        point = _stat(aa, stat) - _stat(bb, stat)
        boot = bootstrap_diff_ci(aa, bb, stat=stat, n_boot=n_boot, ci=ci, seed=seed)
        test = mann_whitney_u(aa, bb)
        hl = hodges_lehmann_shift(aa, bb)
        n1, n2 = len(aa), len(bb)
        effect = (2.0 * test["u1"] / (n1 * n2) - 1.0) if n1 and n2 else 0.0
        effect_name = "rank-biserial from U1: 2*U1/(n1*n2)-1 (positive = A > B)"
    lo, hi = boot["lo"], boot["hi"]
    excludes_zero = bool(lo is not None and hi is not None and (lo > 0.0 or hi < 0.0))
    exceeds_mde = bool(mde is not None and point is not None and abs(point) > float(mde))
    decision = "inconclusive"
    if excludes_zero and exceeds_mde:
        if lower_is_better:
            decision = "regression" if point > 0 else "improvement"
        else:
            decision = "regression" if point < 0 else "improvement"
    elif excludes_zero:
        decision = "ci_excludes_zero_below_mde"
    out = {
        "metric": metric, "paired": bool(paired), "stat": stat,
        "a_n": len(aa), "b_n": len(bb), "a": summarize(aa), "b": summarize(bb),
        "diff": point, "diff_definition": "A - B",
        "ci95": [lo, hi], "bootstrap": boot,
        "test": test, "hodges_lehmann": hl,
        "effect_size": effect, "effect_size_name": effect_name,
        "mde": mde, "ci_excludes_zero": excludes_zero,
        "exceeds_mde": exceeds_mde, "lower_is_better": bool(lower_is_better),
        "decision": decision,
    }
    return out


# ------------------------------------------------------------- run aggregation

def _entry_data(entry):
    if isinstance(entry, dict) and "data" in entry and isinstance(entry["data"], dict):
        return entry["data"]
    return entry if isinstance(entry, dict) else None


def _counter_delta(values):
    vals = [int(v) for v in (values or []) if v is not None]
    if not vals:
        return None
    if all(b >= a for a, b in zip(vals, vals[1:])):
        return vals[-1] - vals[0]
    # counter reset (capture/app restart): last value is the count since reset
    return vals[-1]


def summarize_events(events):
    """Count event kinds and classify invalid/warning events."""
    counts = {}
    invalid = {}
    soft = {}
    warnings = {}
    first_frame = False
    handshake = None
    for ev in events or []:
        if isinstance(ev, str):
            ev = parse_event(ev)
        if not ev:
            continue
        kind = ev.get("kind") if isinstance(ev, dict) else None
        if not kind:
            continue
        counts[kind] = counts.get(kind, 0) + 1
        if kind in INVALID_EVENT_KINDS:
            invalid[kind] = invalid.get(kind, 0) + 1
        if kind in SOFT_EVENT_KINDS:
            soft[kind] = soft.get(kind, 0) + 1
        if kind in WARN_EVENT_KINDS:
            warnings[kind] = warnings.get(kind, 0) + 1
        if kind == "first_frame":
            first_frame = True
        if kind == "handshake" and handshake is None:
            handshake = ev
    return {
        "total": sum(counts.values()),
        "counts": dict(sorted(counts.items())),
        "invalid_count": sum(invalid.values()),
        "invalid_counts": dict(sorted(invalid.items())),
        "soft_event_count": sum(soft.values()),
        "soft_counts": dict(sorted(soft.items())),
        "warning_count": sum(warnings.values()),
        "warning_counts": dict(sorted(warnings.items())),
        "hard_event_count": sum(counts.get(k, 0) for k in HARD_EVENT_KINDS),
        "first_frame_seen": first_frame,
        "handshake": handshake,
    }


def build_run_metrics(samples, phone_perf=None, native_perf=None, events=None):
    """Aggregate per-2s samples + raw logcat/native lines into run metrics.

    ``phone_perf`` entries are dicts from parse_phone_perf (or {"data": ...});
    ``native_perf`` from parse_native_perf; ``events`` from parse_event.
    When the raw lists are omitted they are gathered from the samples.
    """
    samples = list(samples or [])
    gathered_phone = []
    gathered_native = []
    gathered_events = []
    for s in samples:
        for e in s.get("logcat_perf") or []:
            d = _entry_data(e)
            if d is not None:
                gathered_phone.append(d)
        for e in s.get("native_perf") or []:
            d = _entry_data(e)
            if d is not None:
                gathered_native.append(d)
        for e in s.get("events") or []:
            gathered_events.append(e)
    if phone_perf is None:
        phone_perf = gathered_phone
    if native_perf is None:
        native_perf = gathered_native
    if events is None:
        events = gathered_events
    phone_perf = [d for d in (_entry_data(e) for e in phone_perf) if d is not None]
    native_perf = [d for d in (_entry_data(e) for e in native_perf) if d is not None]
    events = list(events or [])

    capture_fps = []
    capture_cum = []
    host_fps = []
    host_mbps = []
    for s in samples:
        if s.get("capture_fps") is not None:
            capture_fps.append(s["capture_fps"])
        if s.get("capture_fps_cumulative") is not None:
            capture_cum.append(s["capture_fps_cumulative"])
        h = s.get("host") or {}
        if h.get("fps") is not None:
            host_fps.append(h["fps"])
        if h.get("mbps") is not None:
            host_mbps.append(h["mbps"])

    client_reports = []
    seen = set()
    for s in samples:
        c = s.get("client") or {}
        st = c.get("stats")
        at = c.get("at_epoch")
        if not st:
            continue
        key = None
        if at is not None:
            key = round(float(at), 6)
        if key is not None:
            if key in seen:
                continue
            seen.add(key)
        client_reports.append(st)
    recv = [r.get("recv_fps") for r in client_reports]
    shown = [r.get("shown_fps") for r in client_reports]
    kbps = [r.get("kbps") for r in client_reports]
    lat2s = [r.get("latency_ms") for r in client_reports]
    mbps_client = [float(k) / 1000.0 for k in _clean(kbps)]

    def _vals(lines, key):
        return [d.get(key) for d in lines if d.get(key) is not None]

    def _stats(lines, key):
        return summarize(_vals(lines, key))

    perf_p50 = _stats(phone_perf, "latency_p50_ms")
    perf_p90 = _stats(phone_perf, "latency_p90_ms")
    perf_max = _stats(phone_perf, "latency_max_ms")
    dxu1 = summarize(lat2s)
    if dxu1["n"]:
        run_p50 = dxu1["p50"]
        p50_source = "median of unique 2 s DXU1 latency_p50 reports (run-level median)"
    elif perf_p50["n"]:
        run_p50 = perf_p50["p50"]
        p50_source = "median of logcat perf window latency_p50_ms"
    else:
        run_p50 = None
        p50_source = None
    run_p90 = perf_p90["p50"] if perf_p90["n"] else None
    run_max = perf_max["max"] if perf_max["n"] else None
    old_latency = {
        "p50_ms": run_p50,
        "p90_ms": run_p90,
        "p99_ms": None,
        "max_ms": run_max,
        "mean_ms": dxu1["mean"] if dxu1["n"] else perf_p50["mean"],
        "p50_source": p50_source,
        "p90_source": "median of logcat perf window latency_p90_ms" if run_p90 is not None else None,
        "max_source": "max of logcat perf window latency_max_ms" if run_max is not None else None,
        "p99_gap": "existing Android instrumentation emits only p50/p90/max and a 2 s p50 uplink; raw per-frame latency/p99 requires P1 instrumentation",
        "dxu1_p50": dxu1,
        "perf_windows": {
            "n": len(phone_perf),
            "latency_p50_ms": perf_p50,
            "latency_p90_ms": perf_p90,
            "latency_max_ms": perf_max,
            "frames_in_windows": sum(int(d.get("samples") or 0) for d in phone_perf),
        },
    }

    phone_dropped = _counter_delta(_vals(phone_perf, "dropped_out"))
    phone_skipped = _counter_delta(_vals(phone_perf, "skipped"))
    event_summary = summarize_events(events)
    native_dropped = _counter_delta(_vals(native_perf, "dropped"))
    frames_in_windows = sum(int(d.get("samples") or 0) for d in phone_perf)
    dropped_windows = sum(1 for d in phone_perf if d.get("dropped_flag"))
    drop_rate = None
    if phone_dropped is not None and frames_in_windows > 0:
        drop_rate = float(phone_dropped) / float(frames_in_windows)
    dropped_windows_ratio = None
    if phone_perf:
        dropped_windows_ratio = float(dropped_windows) / float(len(phone_perf))

    capture_stats = summarize(capture_fps)
    if capture_stats["n"] == 0:
        capture_stats = summarize(capture_cum)
    capture_frames = None
    capture_bytes = None
    for s in reversed(samples):
        c = s.get("capture") or {}
        if c.get("frames") is not None:
            capture_frames = c["frames"]
            capture_bytes = c.get("bytes")
            break

    metrics = {
        "samples": {
            "count": len(samples),
            "duration_s": (samples[-1].get("elapsed_s") if samples else None),
            "interval_s": (samples[1].get("elapsed_s", 0.0) - samples[0].get("elapsed_s", 0.0)) if len(samples) > 1 else None,
        },
        "capture": {
            "fps": capture_stats,
            "fps_cumulative": summarize(capture_cum),
            "frames_total": capture_frames,
            "bytes_total": capture_bytes,
        },
        "host": {
            "fps": summarize(host_fps),
            "mbps": summarize(host_mbps),
        },
        "client": {
            "report_count": len(client_reports),
            "recv_fps": summarize(recv),
            "shown_fps": summarize(shown),
            "mbps": summarize(mbps_client),
            "latency_p50_ms": dxu1,
            "fresh_ratio": None,
            "fresh_ratio_gap": "not emitted by current instrumentation; P1",
        },
        "old_latency": old_latency,
        "phone_perf": {
            "window_count": len(phone_perf),
            "fps": _stats(phone_perf, "fps"),
            "mbps": _stats(phone_perf, "mbps"),
            "latency_p50_ms": perf_p50,
            "latency_p90_ms": perf_p90,
            "latency_max_ms": perf_max,
            "net_ms": _stats(phone_perf, "net_ms"),
            "iq_ms": _stats(phone_perf, "iq_ms"),
            "dec_ms": _stats(phone_perf, "dec_ms"),
            "codec_ms": _stats(phone_perf, "codec_ms"),
            "dropped_out_last": (int(_vals(phone_perf, "dropped_out")[-1]) if _vals(phone_perf, "dropped_out") else None),
            "dropped_out_delta": phone_dropped,
            "skipped_last": (int(_vals(phone_perf, "skipped")[-1]) if _vals(phone_perf, "skipped") else None),
            "skipped_delta": phone_skipped,
            "dropped_windows": dropped_windows,
            "dropped_windows_ratio": dropped_windows_ratio,
            "frames_in_windows": frames_in_windows,
            "drop_rate": drop_rate,
            "drop_rate_denominator": "phone_perf.frames_in_windows (sum of samples= across measurement-window perf lines)",
        },
        "native_perf": {
            "window_count": len(native_perf),
            "fps": _stats(native_perf, "fps"),
            "mbps": _stats(native_perf, "mbps"),
            "enc_p50_ms": _stats(native_perf, "enc_p50_ms"),
            "enc_p90_ms": _stats(native_perf, "enc_p90_ms"),
            "enc_max_ms": _stats(native_perf, "enc_max_ms"),
            "acq_gap_p50_ms": _stats(native_perf, "acq_gap_p50_ms"),
            "repeats_max": max([int(d.get("repeats_max") or 0) for d in native_perf], default=None),
            "repeats_run_last": (int(native_perf[-1].get("repeats_run") or 0) if native_perf else None),
            "dropped_last": (int(native_perf[-1].get("dropped") or 0) if native_perf else None),
            "dropped_delta": native_dropped,
            "dropped_max": max([int(d.get("dropped_max") or 0) for d in native_perf], default=None),
        },
        "events": event_summary,
    }
    return metrics


def headline_metrics(metrics):
    """Flatten the scalar metrics used for A/A and A/B comparisons."""
    m = metrics or {}
    ol = m.get("old_latency") or {}
    cap = (m.get("capture") or {}).get("fps") or {}
    host = m.get("host") or {}
    client = m.get("client") or {}
    pp = m.get("phone_perf") or {}
    np_ = m.get("native_perf") or {}
    ev = m.get("events") or {}

    def _get(d, *keys):
        cur = d
        for k in keys:
            if not isinstance(cur, dict):
                return None
            cur = cur.get(k)
        return cur

    return {
        "old_latency_p50_ms": ol.get("p50_ms"),
        "old_latency_p90_ms": ol.get("p90_ms"),
        "old_latency_p99_ms": ol.get("p99_ms"),
        "old_latency_max_ms": ol.get("max_ms"),
        "old_latency_p50_dxu1_mean_ms": _get(ol, "dxu1_p50", "mean"),
        "old_latency_p50_reports": _get(ol, "dxu1_p50", "n"),
        "capture_fps_mean": cap.get("mean"),
        "capture_fps_min": cap.get("min"),
        "capture_fps_p50": cap.get("p50"),
        "capture_fps_n": cap.get("n"),
        "host_fps_mean": _get(host, "fps", "mean"),
        "host_mbps_mean": _get(host, "mbps", "mean"),
        "client_recv_fps_mean": _get(client, "recv_fps", "mean"),
        "client_recv_fps_min": _get(client, "recv_fps", "min"),
        "client_shown_fps_mean": _get(client, "shown_fps", "mean"),
        "client_shown_fps_min": _get(client, "shown_fps", "min"),
        "client_mbps_mean": _get(client, "mbps", "mean"),
        "client_reports": client.get("report_count"),
        "net_ms_median": _get(pp, "net_ms", "p50"),
        "iq_ms_median": _get(pp, "iq_ms", "p50"),
        "dec_ms_median": _get(pp, "dec_ms", "p50"),
        "codec_ms_median": _get(pp, "codec_ms", "p50"),
        "phone_perf_windows": pp.get("window_count"),
        "dropped_out": pp.get("dropped_out_delta"),
        "dropped_out_rate": pp.get("drop_rate"),
        "dropped_windows": pp.get("dropped_windows"),
        "skipped_delta": pp.get("skipped_delta"),
        "hard_events": ev.get("hard_event_count"),
        "soft_events": ev.get("soft_event_count"),
        "invalid_events": ev.get("invalid_count"),
        "events_total": ev.get("total"),
        "native_fps_mean": _get(np_, "fps", "mean"),
        "native_mbps_mean": _get(np_, "mbps", "mean"),
        "native_enc_p50_ms_median": _get(np_, "enc_p50_ms", "p50"),
        "native_enc_p90_ms_median": _get(np_, "enc_p90_ms", "p50"),
        "native_repeats_max": np_.get("repeats_max"),
        "native_dropped": np_.get("dropped_delta"),
        "native_windows": np_.get("window_count"),
        "fresh_ratio": None,
        "true_present_p50_ms": None,
    }
