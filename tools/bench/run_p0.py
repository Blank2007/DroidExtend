#!/usr/bin/env python3
"""Stage-0 P0 baseline runner for DroidExtend (extend / 2560x1600@120).

The runner drives the *unmodified* 2.4.9 host stack (host/session.py) against a
real phone, renders the benchmark pattern from tools/bench/scene.py on the
virtual display, collects Android logcat and native capture windows, and writes
reproducible raw + summary artifacts.  It never fabricates measurements: every
number in summary.json comes from a collected sample or is null with a reason.

Usage (short):
  python -B tools/bench/run_p0.py --preflight --repo D:/probe_test/droid-extend --admin-port 47123
  python -B tools/bench/run_p0.py --repo D:/probe_test/droid-extend --mode static --out D:/probe_test/bench_runs/p0_static --admin-port 47123
  python -B tools/bench/run_p0.py --dry-run

See docs/阶段0-性能基线与测试计划.md (English: docs/STAGE0_BENCH_PLAN.en.md).
"""
from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import math
import os
import shutil
import subprocess
import sys
import threading
import time
import traceback
import uuid

BENCH_DIR = os.path.dirname(os.path.abspath(__file__))
MAIN_REPO = os.path.dirname(os.path.dirname(BENCH_DIR))
if BENCH_DIR not in sys.path:
    sys.path.insert(0, BENCH_DIR)

import env as envlib          # noqa: E402  (tools/bench/env.py)
import scene as scenelib      # noqa: E402  (tools/bench/scene.py)
import stats as statslib      # noqa: E402  (tools/bench/stats.py)

# Establish per-monitor-v2 DPI awareness before anything reads Win32 screen
# coordinates (Session.apply_display, verify_visible, GDI pixel sampling).
# scene.py owns the cached, portable helper; host/win_display.set_dpi_aware()
# called later by env.collect_display() is idempotent.
DPI_MODE = scenelib._dpi_aware()

RUNNER_VERSION = "0.1.0"
SUMMARY_SCHEMA = "droidextend.bench.p0.summary/1"
CONFIG_SCHEMA = "droidextend.bench.p0.config/1"
DEFAULT_MODEL = "24091RPADC"
DEFAULT_ADMIN_PORT = 47123
DEFAULT_REPO = "D:/probe_test/droid-extend"
SCENE_TITLE_PREFIX = "DroidExtend bench p0"
# The scene window is created by a separate process that writes its ready
# file immediately after its first successful self-check, then lifts itself;
# the runner re-verifies with a short retry so a briefly unmapped or
# mid-lift window is not mistaken for a permanent mismatch.
SCENE_VERIFY_ATTEMPTS = 8
SCENE_VERIFY_DELAY = 0.1
APP_PACKAGE = "com.droidextend"
APP_COMPONENT = "com.droidextend/.MainActivity"
LOGCAT_TAG = "DroidExtend:V"

# Fixed main configuration (P0 main line, see plan doc).  Overridable only via
# --config-json; CLI flags override display geometry/fps.  gop=0 means an
# infinite GOP on the native encoder (IDR only on demand via Capture.request_idr);
# the ffmpeg fallback cannot do infinite GOP and uses a 1 s GOP, which is
# recorded in each round's backend_used.
MAIN_SESSION_CONFIG = {
    "mode": "extend",
    "position": "right",
    "width": 2560,
    "height": 1600,
    "hz": 120,
    "fps": 120,
    "encoder": "h264_nvenc",
    "rate_control": "vbr",
    "quality": 20,
    "bitrate_mbps": 40,
    "preset": "p1",
    "gop": 0,
    "draw_mouse": False,
    "touch": False,
    "backend": "auto",
    "match_phone": False,
    "auto_launch": False,
    "install_apk": True,
    "reinstall_apk": False,
    "spatial_aq": True,
    "pos_x": 0,
    "pos_y": 0,
    "monitor": "",
}
SESSION_OVERRIDE_KEYS = frozenset(MAIN_SESSION_CONFIG.keys())
CONFIG_EXTRA_KEYS = frozenset({"scene", "sample_interval_s", "session", "notes"})
SCENE_CONFIG_KEYS = frozenset({"seed", "tolerance", "require_monitor_exact", "title"})

# Sample interval of the host-side 2 s windows; must stay 2.0 for P0.
DEFAULT_SAMPLE_INTERVAL = 2.0
DEFAULT_DURATION = 20.0
DEFAULT_WARMUP = 5.0
DEFAULT_ROUNDS = 5
DEFAULT_SCENE_SEED = 185
DEFAULT_SCENE_TOLERANCE = 48.0
DEFAULT_START_TIMEOUT = 25.0
DEFAULT_SCENE_TIMEOUT = 20.0
DEFAULT_LINK_SECONDS = 6.0
DEFAULT_MIN_PHONE_WINDOWS = 2     # phone perf log is throttled (~10 s); 20 s clean round -> 2-4 lines
DEFAULT_MIN_SAMPLES = 5           # 2 s capture samples; 20 s clean round -> 10
DEFAULT_MIN_DXU1_REPORTS = 5      # unique DXU1 reports; 20 s clean round -> ~10
DEFAULT_ADMIN_TIMEOUT = 1800.0
MAX_LOG_LINES_IN_MEMORY = 50000
# P0 baseline validity policy (task-7 rule adjustment, 2026-12-15).
# Known Python 2.4.9 baseline behavior is tolerated and recorded instead of
# invalidating: clock_resync (soft event) and low-rate dropped_out (decoder
# drainLoop keeps only the newest frame).  Rust acceptance targets remain
# stricter (0 resync/clock fix/behind/skipping, dropped_out <= Python and
# <= 0.5%); see docs/阶段0-性能基线与测试计划.md §6 and RUST_AUDIT §10.6.
DROP_RATE_MAX = 0.02
DROP_FRAMES_MAX = 60


# --------------------------------------------------------------------- helpers

def iso_now(ts=None):
    ts = time.time() if ts is None else ts
    return datetime.datetime.fromtimestamp(ts).astimezone().isoformat(timespec="seconds")


def canonical_json(obj):
    return json.dumps(obj, ensure_ascii=False, sort_keys=True, separators=(",", ":"))


def sha256_text(text):
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def write_json(path, obj):
    return envlib.write_json(path, obj)


def write_jsonl(path, rows):
    d = os.path.dirname(os.path.abspath(path))
    if d:
        os.makedirs(d, exist_ok=True)
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8", newline="\n") as f:
        for row in rows:
            f.write(json.dumps(row, ensure_ascii=False) + "\n")
    os.replace(tmp, path)


def read_json(path):
    with open(path, "r", encoding="utf-8") as f:
        return json.load(f)


def now_epoch():
    return time.time()


def _even_size(name, value):
    value = int(value)
    if value <= 0 or value % 2:
        raise ValueError("%s must be a positive even integer (got %r)" % (name, value))
    return value


def validate_session_config(cfg):
    """Validate the session cfg fields P0 depends on; returns a copy."""
    out = dict(cfg)
    out["width"] = _even_size("width", out["width"])
    out["height"] = _even_size("height", out["height"])
    out["hz"] = int(out["hz"])
    out["fps"] = int(out["fps"])
    if not (10 <= out["hz"] <= 240):
        raise ValueError("hz out of range 10..240: %r" % (out["hz"],))
    if not (1 <= out["fps"] <= 240):
        raise ValueError("fps out of range 1..240: %r" % (out["fps"],))
    if out["mode"] not in ("extend", "mirror"):
        raise ValueError("mode must be extend or mirror: %r" % (out["mode"],))
    if out["mode"] != "extend":
        raise ValueError("P0 baseline requires mode=extend (got %r)" % (out["mode"],))
    if out["position"] not in ("right", "left", "above", "below", "custom"):
        raise ValueError("position invalid: %r" % (out["position"],))
    out["quality"] = int(out["quality"])
    if not (1 <= out["quality"] <= 51):
        raise ValueError("quality out of range 1..51: %r" % (out["quality"],))
    out["bitrate_mbps"] = int(out["bitrate_mbps"])
    if not (1 <= out["bitrate_mbps"] <= 500):
        raise ValueError("bitrate_mbps out of range 1..500: %r" % (out["bitrate_mbps"],))
    if out["rate_control"] not in ("vbr", "cbr"):
        raise ValueError("rate_control must be vbr or cbr: %r" % (out["rate_control"],))
    out["gop"] = int(out["gop"])
    if out["gop"] < 0:
        raise ValueError("gop must be >= 0: %r" % (out["gop"],))
    out["draw_mouse"] = bool(out["draw_mouse"])
    out["touch"] = bool(out["touch"])
    if out["backend"] not in ("auto", "native", "ddagrab", "gdigrab"):
        raise ValueError("backend invalid: %r" % (out["backend"],))
    if out["encoder"] not in ("h264_nvenc", "hevc_nvenc", "h264_amf", "hevc_amf",
                              "h264_qsv", "hevc_qsv", "libx264"):
        raise ValueError("encoder invalid: %r" % (out["encoder"],))
    if out["preset"] not in ("p1", "p2", "p3", "p4", "p5", "p6", "p7"):
        raise ValueError("preset invalid for nvenc: %r" % (out["preset"],))
    out["match_phone"] = bool(out["match_phone"])
    out["auto_launch"] = bool(out["auto_launch"])
    out["install_apk"] = bool(out["install_apk"])
    out["reinstall_apk"] = bool(out["reinstall_apk"])
    out["spatial_aq"] = bool(out["spatial_aq"])
    out["pos_x"] = int(out["pos_x"])
    out["pos_y"] = int(out["pos_y"])
    out["monitor"] = str(out["monitor"] or "")
    return out


def load_config_json(path):
    """Return (session_overrides, extras) from --config-json; unknown keys error."""
    data = read_json(path)
    if not isinstance(data, dict):
        raise ValueError("--config-json must contain a JSON object")
    overrides = {}
    extras = {}
    nested = isinstance(data.get("session"), dict)
    sess = data["session"] if nested else data

    def _apply(k, v):
        if k == "session":
            return
        if k in SESSION_OVERRIDE_KEYS:
            overrides[k] = v
        elif k == "scene":
            if not isinstance(v, dict):
                raise ValueError("config-json 'scene' must be an object")
            for sk, sv in v.items():
                if sk not in SCENE_CONFIG_KEYS:
                    raise ValueError("unknown scene config key: %r" % (sk,))
                extras[sk] = sv
        elif k in CONFIG_EXTRA_KEYS:
            extras[k] = v
        else:
            raise ValueError("unknown config-json key: %r" % (k,))

    for k, v in sess.items():
        _apply(k, v)
    if nested:
        # Top-level scene / sample_interval_s / notes are allowed next to
        # a nested "session" object so both layouts behave the same.
        for k in ("scene", "sample_interval_s", "notes"):
            if k in data and k not in sess:
                _apply(k, data[k])
    return overrides, extras


def compute_config_hash(cfg):
    return sha256_text(canonical_json(cfg))


# ------------------------------------------------------- pure run/summary rules

INVALID_ANOMALY_CODES = frozenset({
    "session_fatal", "client_down", "capture_missing", "capture_dead",
    "capture_stalled", "capture_replaced", "scene_exited", "server_gone",
})


def filter_valid_rounds(rounds):
    """Return rounds that completed measurement with no invalidating reason."""
    return [r for r in (rounds or []) if r.get("ok") and not r.get("invalid")]


def validity_rules_doc(min_phone_windows=DEFAULT_MIN_PHONE_WINDOWS,
                       min_samples=DEFAULT_MIN_SAMPLES,
                       min_dxu1_reports=DEFAULT_MIN_DXU1_REPORTS,
                       max_drop_frames=DROP_FRAMES_MAX,
                       max_drop_rate=DROP_RATE_MAX):
    """Machine-readable description of the P0 validity policy written to summary."""
    return {
        "schema": "droidextend.bench.p0.validity_rules/1",
        "hard_events": sorted(statslib.HARD_EVENT_KINDS),
        "soft_events": sorted(statslib.SOFT_EVENT_KINDS),
        "invalid_events": sorted(statslib.INVALID_EVENT_KINDS),
        "warn_events": sorted(statslib.WARN_EVENT_KINDS),
        "hard_event_rule": (
            "any event in invalid_events during the measurement window invalidates the round "
            "(reason event:<kind>=n); hard_events are invalid and also counted in headline.hard_events"),
        "soft_event_rule": (
            "clock_resync is a known Python 2.4.9 baseline event (StreamClient DRIFT_MIN_US=50, "
            "auto-corrected within +/-1.5 ms); it is counted in baseline_tolerated / headline.soft_events "
            "and does NOT invalidate P0 baseline rounds"),
        "baseline_tolerated_fields": [
            "clock_resync", "dropped_out_delta", "dropped_windows", "drop_rate",
            "dropped_windows_ratio", "max_drop_frames", "max_drop_rate", "gross"],
        "drop_policy": {
            "rule": (
                "dropped_out_delta is tolerated when delta <= max_drop_frames AND drop_rate <= max_drop_rate; "
                "otherwise the round is invalid with reason phone_dropped_out_gross=delta=...,drop_rate=...,frames=...,max_frames=...,max_rate=..."),
            "max_drop_frames": int(max_drop_frames),
            "max_drop_rate": float(max_drop_rate),
            "drop_rate_denominator": (
                "phone_perf.frames_in_windows (sum of samples= across measurement-window phone perf lines); "
                "when the denominator is unavailable only max_drop_frames applies"),
            "dropped_windows_rule": (
                "dropped_windows is informational only (reported in baseline_tolerated.dropped_windows / "
                "dropped_windows_ratio) and never invalidates a round"),
            "still_invalid": [
                "phone_skipped_delta > 0", "native_dropped_delta > 0", "native_dropped_single_window",
                "any invalid event", "anomaly:<code>", "measurement/scene failure",
                "insufficient_phone_perf_windows / insufficient_capture_samples / insufficient_dxu1_reports"],
        },
        "sample_thresholds": {
            "min_phone_windows": int(min_phone_windows),
            "min_samples": int(min_samples),
            "min_dxu1_reports": int(min_dxu1_reports),
            "phone_windows_note": (
                "2.4.9 phone perf log is throttled to ~10 s; a clean 20 s round yields 2-4 windows, "
                "so the P0 default min_phone_windows is 2"),
            "capture_samples_note": "2 s host samples; a clean 20 s round yields 10",
            "dxu1_reports_note": "unique DXU1 client reports (~2 s cadence); a clean 20 s round yields ~10",
        },
        "baseline_vs_acceptance": (
            "P0 Python baseline tolerates known 2.4.9 resync/dropped_out behavior within these thresholds; "
            "Rust acceptance targets remain stricter: 0 resync/clock_fix/behind/skipping and "
            "dropped_out <= Python baseline and <= 0.5% (docs/RUST_AUDIT.en.md §10.6)"),
        "failure_reason_rules": (
            "normal baseline clock_resync/dropped_out/dropped_windows are excluded from failure_reasons; "
            "gross drops and hard events keep the original reason codes"),
    }


def baseline_tolerated_for_metrics(metrics, max_drop_frames=DROP_FRAMES_MAX,
                                  max_drop_rate=DROP_RATE_MAX):
    """Extract the P0 baseline-tolerated events/drops of one round."""
    m = metrics or {}
    ev = m.get("events") or {}
    pp = m.get("phone_perf") or {}
    soft_counts = ev.get("soft_counts")
    if soft_counts is None:
        counts = ev.get("counts") or {}
        clock_resync = int(counts.get("clock_resync") or 0)
    else:
        clock_resync = int(soft_counts.get("clock_resync") or 0)
    delta_raw = pp.get("dropped_out_delta")
    delta = int(delta_raw) if delta_raw is not None else None
    dropped_windows = int(pp.get("dropped_windows") or 0)
    pw = int(pp.get("window_count") or 0)
    frames_raw = pp.get("frames_in_windows")
    frames = int(frames_raw) if frames_raw is not None else None
    drop_rate = pp.get("drop_rate")
    if drop_rate is None and delta is not None and frames:
        drop_rate = float(delta) / float(frames)
    dw_ratio = pp.get("dropped_windows_ratio")
    if dw_ratio is None and pw:
        dw_ratio = float(dropped_windows) / float(pw)
    gross_frames = delta is not None and delta > int(max_drop_frames)
    gross_rate = drop_rate is not None and float(drop_rate) > float(max_drop_rate)
    return {
        "clock_resync": clock_resync,
        "dropped_out_delta": delta,
        "dropped_windows": dropped_windows,
        "phone_perf_windows": pw,
        "frames_in_windows": frames,
        "drop_rate": drop_rate,
        "dropped_windows_ratio": dw_ratio,
        "max_drop_frames": int(max_drop_frames),
        "max_drop_rate": float(max_drop_rate),
        "gross": bool(gross_frames or gross_rate),
    }


def sample_tick(measure_start, next_t, now, interval, duration):
    """Decide the next capture sample for the measurement loop.

    Samples follow a fixed grid (measure_start + k * interval). If the loop is
    delayed past a whole grid period (a slow status poll or an I/O stall), the
    missed grid points are skipped and a single sample is taken at the real
    elapsed time instead of firing several catch-up samples at the same
    instant. Returns (elapsed_s_or_None, next_t).
    """
    interval = float(interval)
    duration = float(duration)
    if now < next_t - 0.02:
        return None, next_t
    if now - next_t >= interval - 0.02:
        elapsed = min(max(0.0, now - measure_start), duration)
        while next_t <= now:
            next_t += interval
        return elapsed, next_t
    elapsed = min(max(0.0, next_t - measure_start), duration)
    return elapsed, next_t + interval


def evaluate_round_validity(metrics, anomalies=None, scene_at_start=None, scene_at_end=None,
                            min_phone_windows=DEFAULT_MIN_PHONE_WINDOWS,
                            min_samples=DEFAULT_MIN_SAMPLES,
                            min_dxu1_reports=DEFAULT_MIN_DXU1_REPORTS,
                            max_drop_rate=DROP_RATE_MAX,
                            max_drop_frames=DROP_FRAMES_MAX,
                            error=None, measure_done=True):
    """Pure validity rule table for one P0 baseline round; returns reason strings.

    P0 baseline rules:
      * round/measurement/scene failures, anomalies, invalid (hard) events,
        skipped frames, native drops and insufficient samples invalidate;
      * clock_resync is a tolerated SOFT event and never invalidates;
      * dropped_out_delta is tolerated up to max_drop_frames AND drop_rate <= max_drop_rate,
        where drop_rate = dropped_out_delta / frames_in_windows; gross exceedance is
        reported as phone_dropped_out_gross;
      * dropped_windows is informational only and never invalidates.
    """
    reasons = []
    if error:
        reasons.append("round_failed")
    if not measure_done and not error:
        reasons.append("measurement_incomplete")
    if metrics is not None and measure_done:
        ev = metrics.get("events") or {}
        for kind, cnt in sorted((ev.get("invalid_counts") or {}).items()):
            reasons.append("event:%s=%d" % (kind, cnt))
        pp = metrics.get("phone_perf") or {}
        delta_raw = pp.get("dropped_out_delta")
        delta = int(delta_raw) if delta_raw is not None else 0
        frames = pp.get("frames_in_windows")
        drop_rate = pp.get("drop_rate")
        if drop_rate is None and delta_raw is not None and frames:
            drop_rate = float(delta_raw) / float(frames)
        gross_frames = delta > int(max_drop_frames)
        gross_rate = drop_rate is not None and float(drop_rate) > float(max_drop_rate)
        if gross_frames or gross_rate:
            reasons.append(
                "phone_dropped_out_gross=delta=%d,drop_rate=%s,frames=%s,max_frames=%d,max_rate=%s"
                % (delta,
                   ("%.6f" % float(drop_rate)) if drop_rate is not None else "na",
                   frames if frames is not None else "na",
                   int(max_drop_frames), max_drop_rate))
        if (pp.get("skipped_delta") or 0) > 0:
            reasons.append("phone_skipped_delta=%s" % pp.get("skipped_delta"))
        np_ = metrics.get("native_perf") or {}
        if (np_.get("dropped_delta") or 0) > 0:
            reasons.append("native_dropped_delta=%s" % np_.get("dropped_delta"))
        if np_.get("window_count") == 1 and (np_.get("dropped_last") or 0) > 0:
            reasons.append("native_dropped_single_window=%s" % np_.get("dropped_last"))
        pw = int(pp.get("window_count") or 0)
        if pw < int(min_phone_windows):
            reasons.append("insufficient_phone_perf_windows=%d<%d" % (pw, int(min_phone_windows)))
        cap_n = int(((metrics.get("capture") or {}).get("fps") or {}).get("n") or 0)
        if cap_n < int(min_samples):
            reasons.append("insufficient_capture_samples=%d<%d" % (cap_n, int(min_samples)))
        cr = int(((metrics.get("client") or {}).get("report_count")) or 0)
        if cr < int(min_dxu1_reports):
            reasons.append("insufficient_dxu1_reports=%d<%d" % (cr, int(min_dxu1_reports)))
    codes = []
    if isinstance(anomalies, dict):
        codes = list(anomalies.keys())
    elif anomalies:
        for a in anomalies:
            if isinstance(a, str):
                codes.append(a)
            elif isinstance(a, dict) and a.get("code"):
                codes.append(a["code"])
    for code in sorted(set(codes)):
        if code in INVALID_ANOMALY_CODES:
            reasons.append("anomaly:%s" % code)
    if scene_at_start is not None and not scene_at_start.get("ok"):
        reasons.append("scene_not_visible_at_start")
    if scene_at_end is not None and not scene_at_end.get("ok"):
        reasons.append("scene_not_visible_at_end")
    return reasons


def aggregate_valid_rounds(rounds):
    """Aggregate headline metrics across valid rounds only (p50/p90/p99/max/mean/n)."""
    rounds = list(rounds or [])
    valid = filter_valid_rounds(rounds)
    hkeys = []
    for r in rounds:
        for k in (r.get("headline") or {}):
            if k not in hkeys:
                hkeys.append(k)
    metrics = {}
    for k in hkeys:
        vals = [r["headline"].get(k) for r in valid
                if (r.get("headline") or {}).get(k) is not None]
        s = statslib.summarize(vals) if vals else statslib.summarize([])
        s["n_valid_rounds_with_value"] = len(vals)
        s["n_total_rounds"] = len(rounds)
        metrics[k] = s
    return {
        "source": "valid rounds only (ok and not invalid)",
        "valid_rounds": len(valid),
        "metrics": metrics,
    }


def aa_noise_floor_from_rounds(rounds):
    """A/A noise floor from run-to-run dispersion of per-round headline metrics."""
    valid = filter_valid_rounds(rounds)
    aa = {}
    for m in statslib.AA_DEFAULT_METRICS:
        vals = [r["headline"].get(m) for r in valid
                if (r.get("headline") or {}).get(m) is not None]
        if not vals:
            aa[m] = {
                "n": 0, "mean": None, "sd": None, "cv": None, "cv_pct": None,
                "min": None, "max": None, "range": None,
                "p50": None, "p90": None, "p99": None,
                "p50_nr": None, "p90_nr": None, "p99_nr": None,
                "mde": None, "mde_floor": statslib.AA_MDE_FLOORS.get(m, 0.0),
                "mde_rule": "max(2 * sample_SD, mde_floor)",
                "sd_method": "sample (n-1)",
                "reliable": False, "n_rounds": 0,
            }
            continue
        nf = statslib.noise_floor(vals, mde_floor=statslib.AA_MDE_FLOORS.get(m, 0.0))
        nf["reliable"] = len(vals) >= 3
        nf["n_rounds"] = len(vals)
        nf["round_values"] = vals
        nf["waiver_note"] = ("fewer than 3 valid rounds: noise floor is indicative only"
                             if len(vals) < 3 else None)
        aa[m] = nf
    return {
        "source": "same-config P0 rounds (A/A): run-to-run dispersion of per-round headline metrics",
        "method": "sample SD (n-1); MDE = max(2*SD, floor); floors from stats.AA_MDE_FLOORS (latency 1.0 ms, others 0.0)",
        "n_valid_rounds": len(valid),
        "reliable": len(valid) >= 3,
        "reliable_rule": ">=3 valid rounds",
        "note": ("P0 A/A noise floor uses between-round dispersion at the fixed main config; "
                 "it is not a separate A/A replay run. P1 may add a dedicated A/A replay arm."),
        "metrics": aa,
    }


def failure_reasons_from_rounds(rounds):
    """Summarise why rounds failed/were invalidated (for summary.json)."""
    error_codes = {}
    invalid_codes = {}
    failed_rounds = []
    for r in rounds or []:
        if r.get("ok") and not r.get("invalid"):
            continue
        failed_rounds.append(r.get("round"))
        if r.get("error"):
            code = str(r["error"]).split(":", 1)[0]
            error_codes[code] = error_codes.get(code, 0) + 1
        for reason in r.get("invalid_reasons") or []:
            code = str(reason).split("=", 1)[0]
            invalid_codes[code] = invalid_codes.get(code, 0) + 1
    return {"error_codes": error_codes, "invalid_reason_codes": invalid_codes,
            "failed_rounds": failed_rounds}


def baseline_tolerated_from_rounds(rounds):
    """Aggregate P0 baseline-tolerated resync/drop behavior across all rounds."""
    rounds = [r for r in (rounds or []) if isinstance(r, dict)]
    per_round = []
    clock_total = 0
    drop_total = 0
    dropped_windows_total = 0
    frames_total = 0
    rates = []
    measure_s = 0.0
    for r in rounds:
        bt = r.get("baseline_tolerated")
        if not isinstance(bt, dict):
            bt = baseline_tolerated_for_metrics(r.get("metrics"))
        resync = int(bt.get("clock_resync") or 0)
        delta = bt.get("dropped_out_delta")
        delta_i = int(delta) if delta is not None else None
        dw = int(bt.get("dropped_windows") or 0)
        rate = bt.get("drop_rate")
        frames = bt.get("frames_in_windows")
        frame_i = int(frames) if frames is not None else None
        clock_total += resync
        if delta_i is not None:
            drop_total += delta_i
        dropped_windows_total += dw
        if frame_i is not None:
            frames_total += frame_i
        if rate is not None:
            rates.append(float(rate))
        span = r.get("measure_span_s")
        if span is None:
            span = r.get("duration_s")
        if span is not None:
            measure_s += float(span)
        per_round.append({
            "round": r.get("round"),
            "valid": bool(r.get("ok") and not r.get("invalid")),
            "clock_resync": resync,
            "dropped_out_delta": delta_i,
            "dropped_windows": dw,
            "drop_rate": rate,
            "dropped_windows_ratio": bt.get("dropped_windows_ratio"),
            "gross": bool(bt.get("gross")),
        })
    return {
        "source": "all completed rounds (valid and invalid); P0 baseline tolerated clock_resync and low-rate dropped_out",
        "n_rounds": len(rounds),
        "clock_resync_total": clock_total,
        "clock_resync_per_round": [x["clock_resync"] for x in per_round],
        "clock_resync_per_min": (float(clock_total) / (measure_s / 60.0)) if measure_s > 0 else None,
        "dropped_out_total": drop_total,
        "dropped_out_per_round": [x["dropped_out_delta"] for x in per_round],
        "dropped_windows_total": dropped_windows_total,
        "dropped_windows_per_round": [x["dropped_windows"] for x in per_round],
        "drop_rate_per_round": [x["drop_rate"] for x in per_round],
        "drop_rate_mean": (sum(rates) / len(rates)) if rates else None,
        "drop_rate_n": len(rates),
        "frames_in_windows_total": frames_total if frames_total else None,
        "measure_seconds_total": round(measure_s, 3),
        "max_drop_frames": DROP_FRAMES_MAX,
        "max_drop_rate": DROP_RATE_MAX,
        "rounds": per_round,
        "note": (
            "drop_rate = dropped_out_delta / frames_in_windows; dropped_windows_ratio = "
            "dropped_windows / phone_perf_windows; null means the denominator was unavailable; "
            "clock_resync_per_min uses the summed measure_span_s of the rounds"),
    }


# ------------------------------------------------------------------- pinned adb

class PinnedAdb(object):
    """Adb proxy bound to one serial; never lets an emulator slip in.

    All runner/session/adb calls go through this wrapper.  devices() only
    returns the pinned serial, so Session._keep_link can never re-pick a
    different device (and never emulator-5554).  Any run() carrying a different
    -s <serial> raises instead of touching another device.
    """

    def __init__(self, inner, serial):
        self._inner = inner
        self._serial = serial

    @property
    def serial(self):
        return self._serial

    @property
    def exe(self):
        return getattr(self._inner, "exe", None)

    def devices(self):
        rows = self._inner.devices()
        return [r for r in rows if r.get("serial") == self._serial]

    def run(self, *args, **kw):
        args = list(args)
        if "-s" in args:
            i = args.index("-s")
            if i + 1 >= len(args) or args[i + 1] != self._serial:
                raise RuntimeError(
                    "PinnedAdb refused adb call for another serial: %r" % (args,))
        return self._inner.run(*args, **kw)

    def __getattr__(self, name):
        return getattr(self._inner, name)


# ------------------------------------------------------------------- logcat io

class LogcatCollector(object):
    """Reads adb logcat -v epoch for tag DroidExtend into memory + raw file."""

    def __init__(self, adb_exe, serial, raw_path):
        self.adb_exe = adb_exe
        self.serial = serial
        self.raw_path = raw_path
        self.entries = []          # [(local_epoch, raw_line_text)]
        self.lock = threading.Lock()
        self.proc = None
        self.thread = None
        self.fh = None
        self._stopped = False
        self.error = None

    def start(self):
        d = os.path.dirname(os.path.abspath(self.raw_path))
        if d:
            os.makedirs(d, exist_ok=True)
        self.fh = open(self.raw_path, "w", encoding="utf-8", newline="\n", buffering=1)
        cmd = [self.adb_exe, "-s", self.serial, "logcat", "-v", "epoch", "-s", LOGCAT_TAG]
        flags = getattr(subprocess, "CREATE_NO_WINDOW", 0) if os.name == "nt" else 0
        self.proc = subprocess.Popen(
            cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            stdin=subprocess.DEVNULL, creationflags=flags)
        self.thread = threading.Thread(target=self._reader, name="bench-logcat", daemon=True)
        self.thread.start()

    def _reader(self):
        try:
            while True:
                raw = self.proc.stdout.readline()
                if not raw:
                    break
                text = raw.decode("utf-8", "replace")
                ts = time.time()
                with self.lock:
                    if len(self.entries) < MAX_LOG_LINES_IN_MEMORY:
                        self.entries.append((ts, text))
                try:
                    self.fh.write(text if text.endswith("\n") else text + "\n")
                except Exception:
                    pass
        except Exception as exc:  # noqa: BLE001
            self.error = "%s: %s" % (type(exc).__name__, exc)

    def snapshot(self):
        with self.lock:
            return list(self.entries)

    def stop(self):
        if self._stopped:
            return
        self._stopped = True
        try:
            if self.proc is not None and self.proc.poll() is None:
                self.proc.kill()
        except Exception:
            pass
        try:
            if self.proc is not None:
                self.proc.wait(timeout=5)
        except Exception:
            pass
        try:
            if self.thread is not None:
                self.thread.join(timeout=3)
        except Exception:
            pass
        for obj in (getattr(self.proc, "stdout", None), self.fh):
            try:
                if obj is not None:
                    obj.close()
            except Exception:
                pass


# --------------------------------------------------------------- scene process

class SceneProcess(object):
    """Owns the benchmark pattern window on the virtual display."""

    def __init__(self, title, rect, anim, seed, tolerance, require_monitor_exact,
                 timeout, log_path):
        self.title = title
        self.rect = rect
        self.anim = anim
        self.seed = seed
        self.tolerance = tolerance
        self.require_monitor_exact = require_monitor_exact
        self.timeout = timeout
        self.log_path = log_path
        self.proc = None
        self.fh = None
        self.ready_path = None
        self.ready = None
        self.start_error = None

    def start(self, ready_path):
        self.ready_path = ready_path
        try:
            if os.path.exists(ready_path):
                os.remove(ready_path)
        except Exception:
            pass
        d = os.path.dirname(os.path.abspath(self.log_path))
        if d:
            os.makedirs(d, exist_ok=True)
        self.fh = open(self.log_path, "a", encoding="utf-8", newline="\n", buffering=1)
        cmd = [
            sys.executable, "-B", os.path.join(BENCH_DIR, "scene.py"),
            "--title", self.title,
            "--left", str(self.rect["left"]), "--top", str(self.rect["top"]),
            "--width", str(self.rect["width"]), "--height", str(self.rect["height"]),
            "--ready-file", ready_path,
            "--seed", str(int(self.seed)),
            "--tolerance", str(float(self.tolerance)),
            "--duration", "0",
            "--verify-timeout", str(max(3.0, min(10.0, float(self.timeout) - 3.0))),
        ]
        if self.anim:
            cmd.append("--anim")
        if self.require_monitor_exact:
            cmd.append("--require-monitor-exact")
        flags = getattr(subprocess, "CREATE_NO_WINDOW", 0) if os.name == "nt" else 0
        self.proc = subprocess.Popen(
            cmd, stdout=self.fh, stderr=subprocess.STDOUT,
            stdin=subprocess.DEVNULL, creationflags=flags)
        return self.wait_ready()

    def alive(self):
        return self.proc is not None and self.proc.poll() is None

    def wait_ready(self):
        deadline = time.time() + float(self.timeout)
        last_err = None
        while time.time() < deadline:
            if os.path.exists(self.ready_path):
                try:
                    data = read_json(self.ready_path)
                except Exception as exc:  # noqa: BLE001
                    last_err = "ready file unreadable: %s" % exc
                    data = None
                if isinstance(data, dict) and data.get("ready_at_epoch"):
                    self.ready = data
                    if data.get("ok") and data.get("verified"):
                        return self.verify()
                    return {"ok": False, "verified": False,
                            "error": "scene reported not visible: %s" % (data.get("error") or "unknown"),
                            "ready": data}
            if self.proc is not None and self.proc.poll() is not None and not os.path.exists(self.ready_path):
                return {"ok": False, "verified": False,
                        "error": "scene process exited early (rc=%s); see scene.log" % self.proc.returncode}
            time.sleep(0.1)
        return {"ok": False, "verified": False,
                "error": "timeout waiting for scene ready file (%ss); %s" % (self.timeout, last_err or "")}

    def verify(self):
        """Verify the scene window, retrying briefly on transient mismatches.

        The scene process writes its ready file right after its own checks
        pass and then calls root.lift(); the runner may therefore observe a
        just-mapped / just-lifted window for a few frames.  A short 8 x 100 ms
        retry distinguishes that transient state from a permanent mismatch
        (wrong display, DPI scaling, occluded window) instead of failing the
        whole run on the first sample.
        """
        last = None
        for attempt in range(1, SCENE_VERIFY_ATTEMPTS + 1):
            r = _rect_tuple(self.rect)
            try:
                res = scenelib.verify_visible(
                    self.title, r[0], r[1], r[2], r[3],
                    require_monitor_exact=bool(self.require_monitor_exact),
                    tolerance=float(self.tolerance))
            except Exception as exc:  # noqa: BLE001
                res = {"ok": False, "verified": False,
                       "error": "verify_visible raised: %s: %s" % (type(exc).__name__, exc)}
            res = dict(res)
            res["ok"] = bool(res.get("verified"))
            res["verify_attempt"] = attempt
            last = res
            if res["ok"]:
                return res
            if attempt < SCENE_VERIFY_ATTEMPTS:
                time.sleep(SCENE_VERIFY_DELAY)
        return last

    def restore(self):
        try:
            return bool(scenelib.restore_scene(self.title))
        except Exception:
            return False

    def stop(self):
        try:
            if self.proc is not None and self.proc.poll() is None:
                self.proc.terminate()
                try:
                    self.proc.wait(timeout=2)
                except Exception:
                    self.proc.kill()
                    try:
                        self.proc.wait(timeout=3)
                    except Exception:
                        pass
        except Exception:
            pass
        try:
            if self.fh is not None:
                self.fh.close()
        except Exception:
            pass


def _rect_tuple(rect):
    left = int(rect.get("left", 0))
    top = int(rect.get("top", 0))
    w = rect.get("width")
    h = rect.get("height")
    if w is None and rect.get("right") is not None:
        w = int(rect["right"]) - left
    if h is None and rect.get("bottom") is not None:
        h = int(rect["bottom"]) - top
    return left, top, int(w), int(h)


# --------------------------------------------------------------- device helpers

def do_unlock(adb, serial, log, attempts=15, pause=0.6):
    """Wake and dismiss keyguard; mirrors the proven e2e185 sequence."""
    info = {"ok": False, "attempts": 0, "method": None, "last_out": "", "error": None}
    size = None
    try:
        size = adb.physical_size(serial)
    except Exception:
        size = None
    w, h = (size if size else (1280, 800))
    for i in range(attempts):
        info["attempts"] = i + 1
        try:
            adb.shell(serial, "input", "keyevent", "KEYCODE_WAKEUP", timeout=10)
            adb.shell(serial, "wm", "dismiss-keyguard", timeout=10)
        except Exception as exc:  # noqa: BLE001
            info["error"] = "%s: %s" % (type(exc).__name__, exc)
        time.sleep(pause)
        try:
            rc, out = adb.shell(serial, "dumpsys window | grep isKeyguardShowing", timeout=15)
        except Exception as exc:  # noqa: BLE001
            rc, out = 1, str(exc)
        out = (out or "").strip()
        info["last_out"] = out[:300]
        if rc == 0 and "isKeyguardShowing=false" in out:
            info["ok"] = True
            info["method"] = "keyguard_false"
            return info
        # Swipe up to dismiss a secure/pattern-less keyguard.
        try:
            x = int(w * 0.5)
            y1 = int(h * 0.80)
            y2 = int(h * 0.25)
            adb.shell(serial, "input", "swipe", str(x), str(y1), str(x), str(y2), "200", timeout=10)
        except Exception:
            pass
    return info


def measure_link(adb, serial, seconds, log):
    """One USB link throughput sample via host/linkspeed.measure; never raises."""
    try:
        import linkspeed as linklib
        raw = linklib.measure(adb, serial, seconds=float(seconds),
                              log=lambda m, t=None: log("  link: " + str(m)))
        out = dict(raw or {})
        try:
            out["verdict"] = linklib.verdict(float(out.get("mbps") or 0.0))
        except Exception:
            out["verdict"] = None
        return out
    except Exception as exc:  # noqa: BLE001
        return {"mbps": 0.0, "bytes": 0, "seconds": 0.0, "error": "%s: %s" % (type(exc).__name__, exc),
                "verdict": None}


# ------------------------------------------------------------------- main runner

class Runner(object):
    def __init__(self, args, out_dir, repo, cfg, extras, serial, model, device_selection):
        self.args = args
        self.out_dir = out_dir
        self.repo = repo
        self.cfg = cfg
        self.extras = extras
        self.serial = serial
        self.model = model
        self.device_selection = device_selection
        self.config_sha256 = compute_config_hash(cfg)
        self.run_id = time.strftime("%Y%m%d-%H%M%S") + "-" + uuid.uuid4().hex[:6]
        self.mode = args.mode
        self.scene_title = "%s %s %s" % (SCENE_TITLE_PREFIX, self.run_id, args.mode)
        self.log_path = os.path.join(out_dir, "run.log")
        self.t0 = time.time()
        self.log_fh = None
        self.host = None
        self.adb_mod = None
        self.session_mod = None
        self.adb = None
        self.session = None
        self.scene = None
        self.rect = None
        self.rect_source = None
        self.display_applied = False
        self.linkspeed_before = None
        self.linkspeed_after = None
        self.devices = None
        self.env = None
        self.env_path = None
        self.config_path = None
        self.warnings = []
        self.top_error = None
        self.rounds = []
        self.min_phone_windows = (DEFAULT_MIN_PHONE_WINDOWS
                                  if args.min_phone_windows is None else int(args.min_phone_windows))
        self.min_samples = (DEFAULT_MIN_SAMPLES
                            if args.min_samples is None else int(args.min_samples))
        self.min_dxu1_reports = (DEFAULT_MIN_DXU1_REPORTS
                                 if getattr(args, "min_dxu1_reports", None) is None
                                 else int(args.min_dxu1_reports))

    # -- logging -----------------------------------------------------------
    def _open_log(self):
        self.log_fh = open(self.log_path, "a", encoding="utf-8", newline="\n", buffering=1)

    def log(self, msg, kind=None):
        line = "[%s] %s" % (datetime.datetime.now().strftime("%H:%M:%S"), msg)
        if kind == "err":
            line = "[%s] ERROR %s" % (datetime.datetime.now().strftime("%H:%M:%S"), msg)
        try:
            print(line, flush=True)
        except Exception:
            pass
        try:
            if self.log_fh is not None:
                self.log_fh.write(line + "\n")
        except Exception:
            pass

    def _host_log(self, msg, kind=None):
        self.log("host: " + str(msg), kind)

    def _load_host(self):
        host = os.path.join(self.repo, "host")
        if host not in sys.path:
            sys.path.insert(0, host)
        import adb as adb_mod
        import session as session_mod
        self.adb_mod = adb_mod
        self.session_mod = session_mod
        adb_exe = envlib.adb_path(self.repo)
        self.adb_exe = adb_exe
        base = adb_mod.Adb(exe=adb_exe)
        self.adb = PinnedAdb(base, self.serial)

    # -- config / env artifacts -------------------------------------------
    def _config_doc(self):
        cli = {}
        for k, v in sorted(vars(self.args).items()):
            if k in ("preflight", "dry_run", "elevated_child", "via_admin"):
                continue
            cli[k] = v
        return {
            "schema": CONFIG_SCHEMA,
            "runner": "tools/bench/run_p0.py",
            "runner_version": RUNNER_VERSION,
            "run_id": self.run_id,
            "created_at": iso_now(self.t0),
            "created_at_epoch": self.t0,
            "repo": self.repo,
            "app_version": (self.env or {}).get("repo", {}).get("app_version") if self.env else None,
            "serial": self.serial,
            "model": self.model,
            "device_selection": self.device_selection,
            "scene": self._scene_config(),
            "session_cfg": self.cfg,
            "config_sha256": self.config_sha256,
            "config_hash_rule": "sha256(canonical JSON: sort_keys, separators=(',', ':'), UTF-8, ensure_ascii=False) of session_cfg",
            "rounds": self.args.rounds,
            "duration_s": self.args.duration,
            "warmup_s": self.args.warmup,
            "warmup_effective_s": self._warmup_effective(),
            "sample_interval_s": self.args.sample_interval,
            "min_phone_windows": self.min_phone_windows,
            "min_samples": self.min_samples,
            "min_dxu1_reports": self.min_dxu1_reports,
            "validity_rules": validity_rules_doc(self.min_phone_windows, self.min_samples,
                                                 self.min_dxu1_reports),
            "cli": cli,
        }

    def _scene_config(self):
        ex = self.extras
        return {
            "mode": self.mode,
            "anim": self.mode == "dynamic",
            "seed": int(ex.get("seed", self.args.scene_seed)),
            "tolerance": float(ex.get("tolerance", self.args.scene_tolerance)),
            "require_monitor_exact": bool(ex.get("require_monitor_exact",
                                                not self.args.no_monitor_exact)),
            "title": self.scene_title,
            "pattern": "tools/bench/scene.py",
        }

    def _warmup_effective(self):
        interval = float(self.args.sample_interval)
        w = float(self.args.warmup)
        if w <= 0:
            return 0.0
        return float(math.ceil(w / interval) * interval)

    def _write_config(self):
        self.config_path = os.path.join(self.out_dir, "config.json")
        write_json(self.config_path, self._config_doc())
        self.log("config: %s (sha256=%s)" % (self.config_path, self.config_sha256[:16]))

    def _collect_env(self, notes=None):
        ls = self.linkspeed_before
        env = envlib.collect_env(
            self.repo, out_dir=self.out_dir, serial=self.serial, model=self.model,
            allow_emulator=False, admin_port=self.args.admin_port,
            devices=self.devices, linkspeed=ls,
            notes=list(notes or []))
        session_cfg = dict(self.cfg)
        if self.rect is not None:
            session_cfg["actual_display_rect"] = dict(self.rect)
        env["bench"] = {
            "runner": "tools/bench/run_p0.py",
            "runner_version": RUNNER_VERSION,
            "run_id": self.run_id,
            "mode": self.mode,
            "config": session_cfg,
            "config_sha256": self.config_sha256,
            "config_hash_rule": "sha256(canonical JSON of session cfg)",
            "rounds_planned": self.args.rounds,
            "duration_s": self.args.duration,
            "warmup_s": self.args.warmup,
            "warmup_effective_s": self._warmup_effective(),
            "sample_interval_s": self.args.sample_interval,
            "min_phone_windows": self.min_phone_windows,
            "min_samples": self.min_samples,
            "min_dxu1_reports": self.min_dxu1_reports,
            "validity_rules": validity_rules_doc(self.min_phone_windows, self.min_samples,
                                                 self.min_dxu1_reports),
            "scene": self._scene_config(),
            "serial_pinned": self.serial,
            "emulator_allowed": False,
            "pinned_adb": True,
            "linkspeed_before": self.linkspeed_before,
            "linkspeed_after": None,
            "started_at": iso_now(self.t0),
            "started_at_epoch": self.t0,
            "finished_at": None,
            "finished_at_epoch": None,
            "status": "running",
        }
        self.env = env
        self.env_path = os.path.join(self.out_dir, "env.json")
        write_json(self.env_path, env)
        self.log("env: %s (%s)" % (self.env_path, envlib.env_short_summary(env).get("serial")))
        return env

    def _finalize_env(self, status):
        if self.env is None:
            return
        env = self.env
        env["bench"]["linkspeed_after"] = self.linkspeed_after
        env["bench"]["finished_at"] = iso_now()
        env["bench"]["finished_at_epoch"] = time.time()
        env["bench"]["status"] = status
        env["bench"]["rounds_done"] = len(self.rounds)
        env["bench"]["rounds_valid"] = len([r for r in self.rounds if r.get("ok")])
        write_json(self.env_path, env)

    def _env_sha256(self):
        if self.env_path and os.path.exists(self.env_path):
            return sha256_file(self.env_path)
        return None

    # -- setup -------------------------------------------------------------
    def _prepare_display(self):
        s = self.session_mod.Session(log=self._host_log)
        self.session = s
        s.cfg.update(self.cfg)
        s.adb = self.adb
        s.serial = self.serial
        s.ask_install = self._ask_install
        self.log("display: apply_display mode=%s target=%dx%d@%d fps=%d position=%s"
                 % (self.cfg["mode"], self.cfg["width"], self.cfg["height"],
                    self.cfg["hz"], self.cfg["fps"], self.cfg["position"]))
        rect = s.apply_display()
        if not isinstance(rect, dict):
            rect = dict(s.rect or {})
        self.rect = rect
        self.rect_source = "Session.apply_display()"
        self.display_applied = bool(s._display_applied)
        r = _rect_tuple(rect)
        self.log("display ready: rect=%s target=%s hz=%s primary=%s"
                 % (r, s.target, rect.get("hz"), rect.get("primary")))
        if r[2] != self.cfg["width"] or r[3] != self.cfg["height"]:
            msg = ("display size adjusted by host: requested %dx%d, actual %dx%d"
                   % (self.cfg["width"], self.cfg["height"], r[2], r[3]))
            self.warnings.append(msg)
            self.log("WARN " + msg)
        return rect

    def _ask_install(self, old_code, new_code, new_name):
        # Bench runs must test the APK shipped in --repo: auto-accept upgrades
        # of an older phone app.  A newer phone app is blocked in preflight.
        self.log("apk: phone versionCode %s is older than repo APK %s (versionCode %s); installing repo APK"
                 % (old_code, new_name, new_code))
        return True

    def _ensure_scene(self, force_restart=False):
        scfg = self._scene_config()
        r = _rect_tuple(self.rect)
        if force_restart and self.scene is not None:
            self.scene.stop()
            self.scene = None
        if self.scene is None or not self.scene.alive():
            self.scene = SceneProcess(
                title=self.scene_title, rect={"left": r[0], "top": r[1], "width": r[2], "height": r[3]},
                anim=scfg["anim"], seed=scfg["seed"], tolerance=scfg["tolerance"],
                require_monitor_exact=scfg["require_monitor_exact"],
                timeout=self.args.scene_timeout,
                log_path=os.path.join(self.out_dir, "scene.log"))
            ready_path = os.path.join(self.out_dir, "scene_ready.json")
            res = self.scene.start(ready_path)
            if not res.get("ok"):
                self.log("scene failed to become visible: %s" % res.get("error"))
                return False, res
            pixels = res.get("pixels") or []
            pix_ok = sum(1 for p in pixels if isinstance(p, dict) and p.get("ok"))
            self.log("scene visible: hwnd=%s rect=%s monitor=%s pixels=%s/%s"
                     % (res.get("hwnd"), res.get("rect"), res.get("monitor"),
                        pix_ok, len(pixels)))
            return True, res
        res = self.scene.verify()
        if not res.get("ok"):
            self.log("scene verify failed; trying restore_scene: %s" % res.get("error"))
            self.scene.restore()
            time.sleep(0.2)
            res = self.scene.verify()
        return bool(res.get("ok")), res

    # -- session round helpers --------------------------------------------
    def _reset_session(self):
        s = self.session
        if s is None:
            return
        s._ever_client = False
        s._link_gone_at = 0.0
        s._link_said = False
        s._link_retry_at = 0.0
        s._link_back = False
        s._last_frames = 0
        s._last_bytes = 0
        s._last = time.time()
        s._last_stat_log = 0.0
        s._stat_seen = None
        s.stats = {"fps": 0.0, "mbps": 0.0, "dropped": 0, "sent": 0}
        s.fatal = None
        s._recover_tries = 0
        s._last_recover = 0.0
        s.capture = None
        s.server = None
        s._capture_cfg = None
        s._stream_fps = 0
        s._stop.clear()

    def _stop_round_session(self):
        s = self.session
        if s is None:
            return
        try:
            s.stop(restore_display=False)
        except Exception as exc:  # noqa: BLE001
            self.log("session.stop(restore_display=False) raised: %s: %s" % (type(exc).__name__, exc))
        self._reset_session()

    def _teardown_final(self):
        if self.scene is not None:
            try:
                self.scene.stop()
            except Exception:
                pass
            self.scene = None
        if self.session is not None:
            try:
                self.session.stop(restore_display=True)
            except Exception as exc:  # noqa: BLE001
                self.log("session.stop(restore_display=True) raised: %s: %s" % (type(exc).__name__, exc))
            self.display_applied = False

    # -- collection helpers ------------------------------------------------
    def _drain_logcat(self, collector, st):
        entries = collector.snapshot()
        n = st["logcat_processed"]
        if n >= len(entries):
            return
        for ts, raw in entries[n:]:
            api = statslib.parse_logcat_line(raw)
            if api["kind"] == "phone_perf":
                d = dict(api["data"])
                d["ts"] = ts
                d["raw"] = raw.rstrip("\r\n")
                st["phone_all"].append(d)
            elif api["kind"] == "event":
                ev = dict(api["event"])
                ev["ts"] = ts
                ev["raw"] = raw.rstrip("\r\n")
                st["events_all"].append(ev)
                if ev.get("kind") == "handshake" and st["handshake"] is None:
                    st["handshake"] = ev
            else:
                if api.get("text", "").strip():
                    st["other_all"].append(raw.rstrip("\r\n"))
        st["logcat_processed"] = len(entries)

    def _poll_client(self, st):
        s = self.session
        srv = getattr(s, "server", None) if s else None
        if srv is None:
            st["conn_up"] = False
            return
        at = float(getattr(srv, "client_stats_at", 0.0) or 0.0)
        stats = getattr(srv, "client_stats", None)
        if stats and at and at != st["last_client_at"]:
            st["last_client_at"] = at
            st["client_reports_seen"].append({
                "ts": time.time(), "at_epoch": at, "stats": dict(stats)})
            if st["first_client_report_ts"] is None:
                st["first_client_report_ts"] = time.time()
        up = getattr(srv, "conn", None) is not None
        if up and not st["conn_up"]:
            if st["first_conn_ts"] is None:
                st["first_conn_ts"] = time.time()
            st["ever_conn"] = True
        st["conn_up"] = up

    def _poll_native(self, st):
        s = self.session
        cap = getattr(s, "capture", None) if s else None
        if cap is None:
            return
        tail = getattr(cap, "err_tail", "") or ""
        if not tail:
            return
        st["capture_tail"] = tail
        for raw in tail.splitlines():
            raw = raw.strip()
            if not raw:
                continue
            if raw in st["native_seen"]:
                continue
            p = statslib.parse_native_perf(raw)
            if p is None:
                if raw not in st["native_other"] and len(st["native_other"]) < 200:
                    st["native_other"].append(raw)
                continue
            st["native_seen"].add(raw)
            entry = dict(p)
            entry["ts"] = time.time()
            entry["raw"] = raw
            st["native_all"].append(entry)

    def _anomaly(self, st, code, now=None):
        now = time.time() if now is None else now
        d = st["anomalies"].get(code)
        if d is None:
            d = {"code": code, "count": 0, "first_ts": now, "last_ts": now}
            st["anomalies"][code] = d
        d["count"] += 1
        d["last_ts"] = now

    def _health(self, st):
        s = self.session
        now = time.time()
        if s is None:
            return
        if s.fatal:
            self._anomaly(st, "session_fatal", now)
        srv = s.server
        if srv is None:
            if st["ever_conn"] or st["ever_cap"]:
                self._anomaly(st, "server_gone", now)
        else:
            if srv.conn is None and st["ever_conn"]:
                self._anomaly(st, "client_down", now)
        cap = s.capture
        if cap is None:
            if st["ever_cap"]:
                self._anomaly(st, "capture_missing", now)
        else:
            st["ever_cap"] = True
            cid = id(cap)
            if st["cap_id"] is None:
                st["cap_id"] = cid
            elif cid != st["cap_id"]:
                self._anomaly(st, "capture_replaced", now)
                st["cap_id"] = cid
            try:
                if cap.dead():
                    self._anomaly(st, "capture_dead", now)
                elif cap.stalled(3.0):
                    self._anomaly(st, "capture_stalled", now)
            except Exception:
                pass
        if st["scene_proc"] is not None and st["scene_proc"].poll() is not None:
            self._anomaly(st, "scene_exited", now)

    def _scene_verify_now(self):
        if self.scene is None:
            return {"ok": False, "verified": False, "error": "scene not started"}
        res = self.scene.verify()
        if not res.get("ok"):
            self.scene.restore()
            time.sleep(0.15)
            res2 = self.scene.verify()
            if res2.get("ok"):
                return res2
        return res

    def _client_latest(self, st, before_ts=None):
        reports = st["client_reports_seen"]
        if not reports:
            return None, None
        rep = reports[-1]
        if before_ts is not None and rep["ts"] > before_ts:
            rep = reports[-1]
        if rep["ts"] <= st.get("measure_start", 0.0) + 1e-9:
            return None, None
        return dict(rep["stats"]), rep["at_epoch"]

    def _take_sample(self, st, elapsed, now=None):
        s = self.session
        now = time.time() if now is None else now
        cap = getattr(s, "capture", None) if s else None
        frames = cap.stats.get("frames") if cap is not None else None
        nbytes = cap.stats.get("bytes") if cap is not None else None
        prev_frames = st["prev_frames"]
        prev_ts = st["prev_sample_ts"]
        cap_fps = None
        if frames is not None and prev_frames is not None and now > prev_ts + 1e-6:
            cap_fps = max(0.0, (int(frames) - int(prev_frames)) / (now - prev_ts))
        cap_cum = None
        if cap is not None:
            try:
                cap_cum = cap.fps()
            except Exception:
                cap_cum = None
        client_stats, client_at = self._client_latest(st, before_ts=now)
        sample = {
            "sample_kind": "window",
            "elapsed_s": round(float(elapsed), 3),
            "local_epoch": now,
            "local_time": iso_now(now),
            "capture_fps": round(cap_fps, 3) if cap_fps is not None else None,
            "capture_fps_cumulative": round(cap_cum, 3) if cap_cum is not None else None,
            "host": {
                "fps": s.stats.get("fps") if s else None,
                "mbps": s.stats.get("mbps") if s else None,
            },
            "client": {"stats": client_stats, "at_epoch": client_at} if client_stats else None,
            "capture": {
                "frames": frames,
                "bytes": nbytes,
                "dropped": (cap.stats.get("dropped") if cap is not None else None),
            } if cap is not None else None,
            "backend_used": getattr(cap, "backend_used", None) if cap is not None else None,
            "stream_fps": getattr(s, "_stream_fps", None) if s else None,
        }
        if client_stats:
            st["client_embedded_at"].add(round(float(client_at), 6))
        if frames is not None:
            st["prev_frames"] = int(frames)
            st["prev_sample_ts"] = now
        st["samples"].append(sample)
        return sample

    # -- one round ---------------------------------------------------------
    def run_round(self, idx):
        rdir = os.path.join(self.out_dir, "round_%02d" % idx)
        os.makedirs(rdir, exist_ok=True)
        logcat_path = os.path.join(rdir, "logcat_raw.txt")
        raw_path = os.path.join(rdir, "raw.jsonl")
        events_path = os.path.join(rdir, "events_all.jsonl")
        phone_path = os.path.join(rdir, "phone_perf_all.jsonl")
        native_path = os.path.join(rdir, "native_perf_all.jsonl")
        tail_path = os.path.join(rdir, "capture_stderr_tail.txt")
        round_path = os.path.join(rdir, "round.json")
        s = self.session
        log = self.log
        round_started = time.time()
        log("=== round %d/%d start (mode=%s) ===" % (idx, self.args.rounds, self.mode))

        st = {
            "logcat_processed": 0, "phone_all": [], "events_all": [], "other_all": [],
            "handshake": None, "client_reports_seen": [], "last_client_at": 0.0,
            "conn_up": False, "ever_conn": False, "first_conn_ts": None,
            "first_client_report_ts": None, "native_seen": set(), "native_all": [],
            "native_other": [], "capture_tail": "", "anomalies": {}, "samples": [],
            "prev_frames": None, "prev_sample_ts": None, "cap_id": None,
            "ever_cap": False, "scene_proc": None, "measure_start": 0.0,
            "measure_end": 0.0, "client_embedded_at": set(),
        }
        rec = {
            "schema": "droidextend.bench.p0.round/1",
            "round": idx,
            "run_id": self.run_id,
            "mode": self.mode,
            "config_sha256": self.config_sha256,
            "started_at": iso_now(round_started),
            "started_at_epoch": round_started,
            "scene": None, "unlock": None, "handshake": None,
            "warmup_s": float(self.args.warmup),
            "warmup_effective_s": self._warmup_effective(),
            "duration_s": float(self.args.duration),
            "measure_start_epoch": None, "measure_end_epoch": None,
            "measure_start_at": None, "measure_end_at": None,
            "boundary_source": None,
            "backend_used": None, "stream_fps": None, "encoder": self.cfg.get("encoder"),
            "scene_at_start": None, "scene_at_end": None,
            "anomalies": [], "warnings": [], "invalid": False, "invalid_reasons": [],
            "ok": False, "error": None,
            "samples": 0, "phone_windows": 0, "dxu1_reports": 0,
            "files": {
                "round": "round_%02d/round.json" % idx,
                "raw_samples": "round_%02d/raw.jsonl" % idx,
                "logcat_raw": "round_%02d/logcat_raw.txt" % idx,
                "events_all": "round_%02d/events_all.jsonl" % idx,
                "phone_perf_all": "round_%02d/phone_perf_all.jsonl" % idx,
                "native_perf_all": "round_%02d/native_perf_all.jsonl" % idx,
                "capture_stderr_tail": "round_%02d/capture_stderr_tail.txt" % idx,
            },
            "metrics": None, "headline": None, "old_latency": None,
            "baseline_tolerated": None,
        }
        collector = None
        error = None
        err_trace = None
        measure_done = False
        try:
            # 1) pattern must be visible on the virtual display
            scene_ok, scene_info = self._ensure_scene()
            rec["scene"] = scene_info
            if not scene_ok:
                error = "scene_not_visible: %s" % (scene_info.get("error") or "not verified")
                raise _RoundAbort(error)
            st["scene_proc"] = self.scene.proc

            # 2) unlock phone (round 1 does the real work; later rounds cheap)
            unlock = do_unlock(self.adb, self.serial, log)
            rec["unlock"] = unlock
            if not unlock.get("ok"):
                error = "unlock_failed: %s" % (unlock.get("last_out") or unlock.get("error") or "keyguard still showing")
                raise _RoundAbort(error)

            # 3) fresh app process (same order as e2e185)
            rc, out = self.adb.force_stop(self.serial)
            time.sleep(0.3)
            rc2, out2 = self.adb.start_app(self.serial)
            out2s = (out2 or "").strip()
            if rc2 != 0 or "Error:" in out2s or "Exception" in out2s:
                error = "app_start_failed: rc=%s %s" % (rc2, out2s[:300])
                raise _RoundAbort(error)
            rec["app_start"] = {"force_stop_rc": rc, "start_rc": rc2, "start_out": out2s[:300],
                                "started_at_epoch": time.time()}

            # 4) clear logcat, start reader, then start stream (e2e185: 1.0 s gap)
            rc_c, out_c = self.adb.run("-s", self.serial, "logcat", "-c", timeout=15)
            collector = LogcatCollector(self.adb_exe, self.serial, logcat_path)
            collector.start()
            time.sleep(1.0)

            self._reset_session()
            s.start_stream()
            stream_started = time.time()
            rec["stream_started_at_epoch"] = stream_started

            # 5) wait until client connected, capture running and first phone
            #    perf window arrived (proves decode + presentation path alive).
            ready = self._wait_stream_ready(st, collector, stream_started)
            rec["ready"] = ready
            if not ready.get("ok"):
                error = "stream_not_ready: %s" % (ready.get("error") or "timeout")
                raise _RoundAbort(error)
            rec["handshake"] = ready.get("handshake")
            rec["backend_used"] = ready.get("backend_used") or getattr(
                getattr(s, "capture", None), "backend_used", None)
            rec["stream_fps"] = getattr(s, "_stream_fps", None)
            rec["capture_cfg"] = getattr(s, "_capture_cfg", None)
            st["handshake"] = ready.get("handshake")

            # 6) warmup, aligned up to the 2 s sample grid (5 -> 6 s default)
            warmup_start = time.time()
            warmup_eff = self._warmup_effective()
            warmup_end = warmup_start + warmup_eff
            rec["warmup_start_epoch"] = warmup_start
            rec["warmup_end_epoch"] = warmup_end
            while time.time() < warmup_end:
                self._drain_logcat(collector, st)
                self._poll_client(st)
                self._poll_native(st)
                if s.fatal:
                    error = "session_fatal_during_warmup: %s" % s.fatal
                    raise _RoundAbort(error)
                if self.scene is None or not self.scene.alive():
                    error = "scene_exited_during_warmup"
                    raise _RoundAbort(error)
                time.sleep(min(0.1, max(0.0, warmup_end - time.time())))

            # 7) measurement starts on the first 2 s phone perf window arriving
            #    at/after warmup_end, so window contents are pure measurement.
            boundary_deadline = warmup_end + 8.0
            measure_start = warmup_end
            boundary_source = "fallback_timeout"
            while time.time() < boundary_deadline:
                self._drain_logcat(collector, st)
                self._poll_client(st)
                self._poll_native(st)
                hit = None
                for p in st["phone_all"]:
                    if p["ts"] >= warmup_end:
                        hit = p
                        break
                if hit is not None:
                    measure_start = float(hit["ts"])
                    boundary_source = "phone_perf_window_boundary"
                    break
                if s.fatal:
                    error = "session_fatal_before_measure: %s" % s.fatal
                    raise _RoundAbort(error)
                if not self.scene.alive():
                    error = "scene_exited_before_measure"
                    raise _RoundAbort(error)
                time.sleep(0.05)
            if boundary_source != "phone_perf_window_boundary":
                # No phone perf line arrived within 8 s of warmup_end (the phone
                # logs perf every 5th 2 s report, i.e. every ~10 s, unless it is
                # dropping frames). Start the measurement clock at the baseline
                # snapshot time instead of back-dating it to warmup_end; the
                # capture-fps baseline must cover the same interval as the clock.
                measure_start = time.time()
                rec["warnings"].append("perf_boundary_timeout: no fresh phone perf window within 8 s of warmup_end; measurement shifted to baseline time")
                log("WARN perf boundary timeout; measure_start shifted to baseline time")
            measure_end = measure_start + float(self.args.duration)
            st["measure_start"] = measure_start
            st["measure_end"] = measure_end
            rec["measure_start_epoch"] = measure_start
            rec["measure_end_epoch"] = measure_end
            rec["measure_start_at"] = iso_now(measure_start)
            rec["measure_end_at"] = iso_now(measure_end)
            rec["boundary_source"] = boundary_source
            rec["boundary_shift_s"] = round(max(0.0, measure_start - warmup_end), 3)

            scene_at_start = self._scene_verify_now()
            rec["scene_at_start"] = scene_at_start

            # baseline snapshot for capture fps deltas
            cap0 = getattr(s, "capture", None)
            st["prev_frames"] = (cap0.stats.get("frames") if cap0 is not None else None)
            st["prev_sample_ts"] = time.time() if st["prev_frames"] is not None else measure_start
            interval = float(self.args.sample_interval)
            next_t = measure_start + interval
            last_health = 0.0
            while True:
                now = time.time()
                if now >= measure_end:
                    break
                self._drain_logcat(collector, st)
                self._poll_client(st)
                self._poll_native(st)
                if now - last_health >= 0.25:
                    self._health(st)
                    last_health = now
                elapsed, next_t = sample_tick(measure_start, next_t, now, interval,
                                              float(self.args.duration))
                if elapsed is not None:
                    self._take_sample(st, elapsed, now=now)
                time.sleep(min(0.06, max(0.0, measure_end - time.time())))

            # final drain + final sample at exact duration when grid misses it
            self._drain_logcat(collector, st)
            self._poll_client(st)
            self._poll_native(st)
            self._health(st)
            now_end = time.time()
            if not st["samples"] or st["samples"][-1]["elapsed_s"] < float(self.args.duration) - 0.45:
                self._take_sample(st, float(self.args.duration), now=now_end)
            scene_at_end = self._scene_verify_now()
            rec["scene_at_end"] = scene_at_end
            rec["measure_end_actual_epoch"] = now_end
            rec["measure_span_s"] = round(now_end - measure_start, 3)

            # collect everything before teardown changes the objects
            final_cap = getattr(s, "capture", None)
            if final_cap is not None:
                rec["backend_used"] = getattr(final_cap, "backend_used", rec["backend_used"])
                try:
                    rec["capture_tail"] = getattr(final_cap, "err_tail", "") or ""
                except Exception:
                    rec["capture_tail"] = ""
            rec["capture_stats_final"] = dict(final_cap.stats) if final_cap is not None else None
            rec["stream_stats_final"] = dict(s.stats) if s is not None else None
            rec["ever_client"] = bool(getattr(s, "_ever_client", False))
            measure_done = True

        except _RoundAbort as exc:
            error = str(exc)
            rec["warnings"].extend(self.warnings)
        except Exception as exc:  # noqa: BLE001
            error = "round_exception: %s: %s" % (type(exc).__name__, exc)
            err_trace = traceback.format_exc()
            self.log("round %d exception:\n%s" % (idx, err_trace))
        finally:
            # teardown: stop logcat first, then stream/capture/app (keep VDD+scene)
            if collector is not None:
                try:
                    collector.stop()
                except Exception:
                    pass
            self._stop_round_session()

        # ---- post-round analysis (works on partial data too) --------------
        raw_entries = collector.snapshot() if collector is not None else []
        # collector.stop() has run; snapshot still valid in memory
        # (snapshot was not taken before stop in the abort cases, but the list
        #  is still in memory; make sure entries past the last drain are parsed)
        try:
            n0 = st["logcat_processed"]
            for ts, raw in raw_entries[n0:]:
                api = statslib.parse_logcat_line(raw)
                if api["kind"] == "phone_perf":
                    d = dict(api["data"]); d["ts"] = ts; d["raw"] = raw.rstrip("\r\n")
                    st["phone_all"].append(d)
                elif api["kind"] == "event":
                    ev = dict(api["event"]); ev["ts"] = ts; ev["raw"] = raw.rstrip("\r\n")
                    st["events_all"].append(ev)
            st["logcat_processed"] = len(raw_entries)
        except Exception:
            pass

        m_start = st.get("measure_start") or 0.0
        m_end = st.get("measure_end") or 0.0
        in_window = lambda t: bool(m_start) and (m_start < t <= m_end)  # noqa: E731
        window_phone = [p for p in st["phone_all"] if in_window(p["ts"])]
        window_native = [q for q in st["native_all"] if in_window(q["ts"])]
        window_events = [e for e in st["events_all"] if m_start and m_end and (m_start <= e["ts"] <= m_end)]
        window_client = [c for c in st["client_reports_seen"] if in_window(c["ts"])]

        samples = list(st["samples"])
        # Make sure every DXU1 report received in the measurement window is
        # included in the metrics input; append DXU1-only entries if a report
        # fell between two 2 s snapshots and was not embedded by any sample.
        embedded = set(st["client_embedded_at"])
        for rep in window_client:
            key = round(float(rep["at_epoch"]), 6)
            if key in embedded:
                continue
            embedded.add(key)
            samples.append({
                "sample_kind": "dxu1_only",
                "elapsed_s": float(self.args.duration),
                "local_epoch": rep["ts"],
                "local_time": iso_now(rep["ts"]),
                "capture_fps": None, "capture_fps_cumulative": None,
                "host": None, "capture": None,
                "client": {"stats": dict(rep["stats"]), "at_epoch": rep["at_epoch"]},
                "backend_used": rec.get("backend_used"),
                "stream_fps": rec.get("stream_fps"),
            })

        metrics = None
        metrics_error = None
        try:
            metrics = statslib.build_run_metrics(
                samples,
                phone_perf=[{k: v for k, v in p.items() if k not in ("ts",)} for p in window_phone],
                native_perf=[{k: v for k, v in q.items() if k not in ("ts",)} for q in window_native],
                events=window_events)
        except Exception as exc:  # noqa: BLE001
            metrics_error = "%s: %s" % (type(exc).__name__, exc)
            self.log("WARN build_run_metrics failed: %s" % metrics_error)
        headline = None
        if metrics is not None:
            try:
                headline = statslib.headline_metrics(metrics)
            except Exception as exc:  # noqa: BLE001
                self.log("WARN headline_metrics failed: %s" % exc)

        # ---- validity rules ----------------------------------------------
        warnings = list(rec.get("warnings") or [])
        invalid_reasons = evaluate_round_validity(
            metrics, st["anomalies"], rec.get("scene_at_start"), rec.get("scene_at_end"),
            min_phone_windows=self.min_phone_windows, min_samples=self.min_samples,
            min_dxu1_reports=self.min_dxu1_reports,
            max_drop_rate=DROP_RATE_MAX, max_drop_frames=DROP_FRAMES_MAX,
            error=error, measure_done=measure_done)
        if collector is not None and collector.error:
            warnings.append("logcat_reader_error=%s" % collector.error)

        ok = (error is None) and (not invalid_reasons)
        rec["error"] = error
        rec["error_trace"] = err_trace
        rec["invalid"] = not ok
        rec["invalid_reasons"] = invalid_reasons
        rec["warnings"] = warnings
        rec["ok"] = ok
        rec["metrics"] = metrics
        rec["metrics_error"] = metrics_error
        rec["headline"] = headline
        rec["old_latency"] = (metrics or {}).get("old_latency") if metrics else None
        baseline_tol = baseline_tolerated_for_metrics(metrics)
        rec["baseline_tolerated"] = baseline_tol
        rec["samples"] = len(samples)
        rec["window_samples"] = len(st["samples"])
        rec["phone_windows"] = len(window_phone)
        rec["native_windows"] = len(window_native)
        rec["dxu1_reports"] = len(window_client)
        rec["events_window"] = len(window_events)
        rec["anomalies"] = list(st["anomalies"].values())
        rec["backends"] = {
            "configured": self.cfg.get("backend"),
            "used": rec.get("backend_used"),
            "native_available": bool(rec.get("backend_used") == "native"),
            "gop_config": self.cfg.get("gop"),
            "gop_effective_note": ("0 = infinite GOP on native backend with on-demand IDR; "
                                   "ffmpeg fallback uses a 1 s GOP" if self.cfg.get("gop") == 0 else "explicit gop"),
        }
        rec["metrics_inputs"] = {
            "samples": len(samples),
            "window_samples": len(st["samples"]),
            "dxu1_only_samples": len(samples) - len(st["samples"]),
            "phone_windows": len(window_phone),
            "native_windows": len(window_native),
            "events": len(window_events),
        }
        rec["finished_at"] = iso_now()
        rec["finished_at_epoch"] = time.time()
        rec["elapsed_s"] = round(rec["finished_at_epoch"] - round_started, 3)

        # ---- raw files -----------------------------------------------------
        try:
            write_jsonl(raw_path, samples)
            write_jsonl(events_path, [
                {"ts": e["ts"], "local_time": iso_now(e["ts"]), "kind": e.get("kind"),
                 "text": e.get("text"), "raw": e.get("raw")} for e in st["events_all"]])
            write_jsonl(phone_path, [
                {"ts": p["ts"], "local_time": iso_now(p["ts"]),
                 "in_measurement": in_window(p["ts"]),
                 "data": {k: v for k, v in p.items() if k not in ("ts", "raw")},
                 "raw": p.get("raw")} for p in st["phone_all"]])
            write_jsonl(native_path, [
                {"ts": q["ts"], "local_time": iso_now(q["ts"]),
                 "in_measurement": in_window(q["ts"]),
                 "data": {k: v for k, v in q.items() if k not in ("ts", "raw")},
                 "raw": q.get("raw")} for q in st["native_all"]])
            tail_txt = (rec.get("capture_tail") or st.get("capture_tail") or "")
            if st.get("native_other"):
                tail_txt = tail_txt + "\n\n# other DroidCapture stderr lines seen:\n" + "\n".join(st["native_other"])
            with open(tail_path, "w", encoding="utf-8", newline="\n") as f:
                f.write(tail_txt)
            write_json(round_path, rec)
        except Exception as exc:  # noqa: BLE001
            self.log("WARN failed writing round %d raw files: %s" % (idx, exc))

        log("round %d: %s | samples=%d phone_windows=%d dxu1=%d native=%d events=%d "
            "resync=%s dropped_out=%s drop_rate=%s dropped_windows=%s invalid=%s%s"
            % (idx, "OK" if ok else "INVALID", len(samples), len(window_phone),
               len(window_client), len(window_native), len(window_events),
               baseline_tol.get("clock_resync"), baseline_tol.get("dropped_out_delta"),
               ("%.4f%%" % (100.0 * baseline_tol["drop_rate"])) if baseline_tol.get("drop_rate") is not None else "na",
               baseline_tol.get("dropped_windows"),
               invalid_reasons, (" error=" + error) if error else ""))
        return rec

    def _wait_stream_ready(self, st, collector, stream_started):
        s = self.session
        deadline = stream_started + float(self.args.start_timeout)
        last = ""
        while time.time() < deadline:
            self._drain_logcat(collector, st)
            self._poll_client(st)
            self._poll_native(st)
            if s.fatal:
                return {"ok": False, "error": "session fatal: %s" % s.fatal}
            cap = getattr(s, "capture", None)
            srv = getattr(s, "server", None)
            connected = srv is not None and getattr(srv, "conn", None) is not None
            frames = 0
            if cap is not None:
                try:
                    frames = int(cap.stats.get("frames") or 0)
                except Exception:
                    frames = 0
            if connected and cap is not None and frames > 0 and st["phone_all"]:
                hs = None
                for e in st["events_all"]:
                    if e.get("kind") == "handshake":
                        hs = e
                return {
                    "ok": True,
                    "elapsed_s": round(time.time() - stream_started, 3),
                    "first_conn_ts": st["first_conn_ts"],
                    "first_client_report_ts": st["first_client_report_ts"],
                    "frames_at_ready": frames,
                    "backend_used": getattr(cap, "backend_used", None),
                    "handshake": hs,
                    "phone_perf_at_ready": st["phone_all"][-1] if st["phone_all"] else None,
                }
            last = "connected=%s capture=%s frames=%s phone_perf=%d" % (
                connected, cap is not None, frames, len(st["phone_all"]))
            time.sleep(0.1)
        return {"ok": False, "error": "timeout %.1fs waiting for stream (%s)" % (
            float(self.args.start_timeout), last)}

    # -- whole run ---------------------------------------------------------
    def run(self):
        self._open_log()
        self.log("run %s: repo=%s serial=%s mode=%s rounds=%d duration=%ss warmup=%ss out=%s"
                 % (self.run_id, self.repo, self.serial, self.mode, self.args.rounds,
                    self.args.duration, self.args.warmup, self.out_dir))
        self.log("dpi_aware: %s (set before any screen coordinate read)" % DPI_MODE)
        rc = 0
        status = "failed"
        try:
            self._load_host()
            self._write_config()

            # 0) linkspeed before display attach (needs only adb)
            if not self.args.skip_link:
                self.log("linkspeed: measuring before (%.1fs)..." % self.args.link_seconds)
                self.linkspeed_before = measure_link(self.adb, self.serial,
                                                     self.args.link_seconds, self.log)
                self.log("linkspeed before: %.2f Mbps (%s)"
                         % (float(self.linkspeed_before.get("mbps") or 0.0),
                            self.linkspeed_before.get("verdict") or self.linkspeed_before.get("error")))
            else:
                self.linkspeed_before = {"skipped": True, "error": "skipped by --skip-link"}

            # 1) virtual display (extend, right) + scene window on it
            self._prepare_display()
            scene_ok, scene_info = self._ensure_scene()
            if not scene_ok:
                raise RuntimeError("benchmark scene not visible on virtual display: %s"
                                   % (scene_info.get("error") or scene_info))

            # 2) environment snapshot (display attached, scene verified)
            self._collect_env(notes=self.extras.get("notes"))

            # 3) rounds
            for i in range(1, int(self.args.rounds) + 1):
                if self.top_error:
                    break
                rec = self.run_round(i)
                self.rounds.append(rec)
                time.sleep(0.5)

            # 4) teardown: kill scene, stop stream, detach virtual display
            self._teardown_final()

            # 5) linkspeed after
            if not self.args.skip_link:
                self.log("linkspeed: measuring after (%.1fs)..." % self.args.link_seconds)
                self.linkspeed_after = measure_link(self.adb, self.serial,
                                                    self.args.link_seconds, self.log)
                self.log("linkspeed after: %.2f Mbps (%s)"
                         % (float(self.linkspeed_after.get("mbps") or 0.0),
                            self.linkspeed_after.get("verdict") or self.linkspeed_after.get("error")))
            else:
                self.linkspeed_after = {"skipped": True, "error": "skipped by --skip-link"}

            valid = [r for r in self.rounds if r.get("ok")]
            if valid and len(valid) == len(self.rounds):
                status = "completed"
            elif valid:
                status = "partial"
            else:
                status = "failed"
                rc = 1
            self._finalize_env(status)
            summary = self._build_summary(status)
            summary["env_sha256"] = self._env_sha256()
            summary_path = self._write_summary(summary)
            self.log("summary: %s" % summary_path)
            self.log("status=%s valid=%d/%d report=%s" % (
                status, len(valid), len(self.rounds), summary_path))
        except Exception as exc:  # noqa: BLE001
            self.top_error = "%s: %s" % (type(exc).__name__, exc)
            self.log("FATAL: %s\n%s" % (self.top_error, traceback.format_exc()))
            try:
                self._teardown_final()
            except Exception:
                pass
            # best effort env + summary so the failure is inspectable
            try:
                if self.env is None:
                    self.linkspeed_before = self.linkspeed_before or {"error": "not measured"}
                    self._collect_env(notes=list(self.extras.get("notes") or []) + ["run failed before setup completed"])
                self._finalize_env("failed")
                summary = self._build_summary("failed")
                summary["env_sha256"] = self._env_sha256()
                self._write_summary(summary)
            except Exception as exc2:  # noqa: BLE001
                self.log("WARN could not write failure summary: %s: %s" % (type(exc2).__name__, exc2))
            rc = 1
        finally:
            try:
                self._teardown_final()
            except Exception:
                pass
            try:
                if self.log_fh is not None:
                    self.log_fh.flush()
                    self.log_fh.close()
            except Exception:
                pass
        return rc

    # -- summary -----------------------------------------------------------
    def _build_summary(self, status):
        valid = filter_valid_rounds(self.rounds)
        invalid = [r for r in self.rounds if not (r.get("ok") and not r.get("invalid"))]
        aggregate = aggregate_valid_rounds(self.rounds)
        aa_doc = aa_noise_floor_from_rounds(self.rounds)
        failure = failure_reasons_from_rounds(self.rounds)
        baseline_agg = baseline_tolerated_from_rounds(self.rounds)
        ls = {
            "before": self.linkspeed_before,
            "after": self.linkspeed_after,
        }
        if self.linkspeed_before and not self.linkspeed_before.get("skipped"):
            mb = [float(self.linkspeed_before.get("mbps") or 0.0)]
            if self.linkspeed_after and not self.linkspeed_after.get("skipped"):
                mb.append(float(self.linkspeed_after.get("mbps") or 0.0))
            ls["mbps_samples"] = mb
            ls["min_mbps"] = min(mb)
            ls["max_mbps"] = max(mb)
            ls["mean_mbps"] = sum(mb) / len(mb)
            ls["unit_note"] = "host/linkspeed.measure mbps = confirmed_bytes*8/1048576/elapsed (MiB-based, ~5% above decimal Mbps)"
        elif self.linkspeed_before and self.linkspeed_before.get("skipped"):
            ls["skipped"] = True
        rounds_doc = []
        for r in self.rounds:
            ol = r.get("old_latency") or {}
            rounds_doc.append({
                "round": r.get("round"),
                "ok": r.get("ok"),
                "invalid": r.get("invalid"),
                "invalid_reasons": r.get("invalid_reasons"),
                "error": r.get("error"),
                "warnings": r.get("warnings"),
                "duration_s": r.get("duration_s"),
                "measure_span_s": r.get("measure_span_s"),
                "warmup_s": r.get("warmup_s"),
                "warmup_effective_s": r.get("warmup_effective_s"),
                "boundary_source": r.get("boundary_source"),
                "backend_used": r.get("backend_used"),
                "stream_fps": r.get("stream_fps"),
                "scene": {
                    "verified": bool((r.get("scene") or {}).get("ok")),
                    "hwnd": (r.get("scene") or {}).get("hwnd"),
                    "rect": (r.get("scene") or {}).get("rect"),
                    "monitor": (r.get("scene") or {}).get("monitor"),
                    "monitor_primary": (r.get("scene") or {}).get("monitor_primary"),
                    "pixel_ok": (r.get("scene") or {}).get("pixel_ok"),
                    "at_start_ok": (r.get("scene_at_start") or {}).get("ok"),
                    "at_end_ok": (r.get("scene_at_end") or {}).get("ok"),
                },
                "handshake": r.get("handshake"),
                "unlock": r.get("unlock"),
                "samples": r.get("samples"),
                "window_samples": r.get("window_samples"),
                "phone_windows": r.get("phone_windows"),
                "native_windows": r.get("native_windows"),
                "dxu1_reports": r.get("dxu1_reports"),
                "events_window": r.get("events_window"),
                "anomalies": r.get("anomalies"),
                "baseline_tolerated": (r.get("baseline_tolerated")
                                       or baseline_tolerated_for_metrics(r.get("metrics"))),
                "old_latency": {
                    "p50_ms": ol.get("p50_ms"),
                    "p90_ms": ol.get("p90_ms"),
                    "p99_ms": ol.get("p99_ms"),
                    "max_ms": ol.get("max_ms"),
                    "mean_ms": ol.get("mean_ms"),
                    "p50_source": ol.get("p50_source"),
                    "p90_source": ol.get("p90_source"),
                    "max_source": ol.get("max_source"),
                    "p99_gap": ol.get("p99_gap"),
                    "dxu1_p50": ol.get("dxu1_p50"),
                },
                "headline": r.get("headline"),
                "files": r.get("files"),
            })
        gaps = {
            "old_latency_p99_ms": ("existing 2.4.9 instrumentation emits only per-window p50/p90/max and a 2 s "
                                   "DXU1 p50 uplink; p99 requires raw per-frame latency (P1 instrumentation). "
                                   "summary keeps p99 null and reports p99_gap."),
            "fresh_ratio": "not emitted by current instrumentation; P1",
            "true_present_p50_ms": "not emitted by current instrumentation; P1",
            "fps_native_per_window": "native DroidCapture window is 5 s; phone perf window is 2 s",
        }
        return {
            "schema": SUMMARY_SCHEMA,
            "runner": "tools/bench/run_p0.py",
            "runner_version": RUNNER_VERSION,
            "run_id": self.run_id,
            "generated_at": iso_now(),
            "generated_at_epoch": time.time(),
            "status": status,
            "mode": self.mode,
            "repo": self.repo,
            "app_version": (self.env or {}).get("repo", {}).get("app_version") if self.env else None,
            "serial": self.serial,
            "model": self.model,
            "device_selection": self.device_selection,
            "pinned_adb": True,
            "emulator_allowed": False,
            "config_sha256": self.config_sha256,
            "config_file": "config.json",
            "env_file": "env.json",
            "env_sha256": None,
            "rounds_planned": int(self.args.rounds),
            "rounds_done": len(self.rounds),
            "valid_rounds": len(valid),
            "invalid_rounds": len(invalid),
            "duration_s": float(self.args.duration),
            "warmup_s": float(self.args.warmup),
            "warmup_effective_s": self._warmup_effective(),
            "sample_interval_s": float(self.args.sample_interval),
            "min_phone_windows": self.min_phone_windows,
            "min_samples": self.min_samples,
            "min_dxu1_reports": self.min_dxu1_reports,
            "validity_rules": validity_rules_doc(self.min_phone_windows, self.min_samples,
                                                 self.min_dxu1_reports),
            "baseline_tolerated": baseline_agg,
            "scene": self._scene_config(),
            "display": {
                "requested": {"width": self.cfg["width"], "height": self.cfg["height"],
                              "hz": self.cfg["hz"], "fps": self.cfg["fps"],
                              "mode": self.cfg["mode"], "position": self.cfg["position"]},
                "rect": self.rect,
                "source": self.rect_source,
                "warnings": [w for w in self.warnings if w.startswith("display")],
            },
            "top_error": self.top_error,
            "warnings": list(self.warnings),
            "linkspeed": ls,
            "failure_reasons": failure,
            "rounds": rounds_doc,
            "aggregate": aggregate,
            "aa_noise_floor": aa_doc,
            "gaps": gaps,
            "artifacts": {
                "env": "env.json",
                "config": "config.json",
                "run_log": "run.log",
                "scene_ready": "scene_ready.json",
                "scene_log": "scene.log",
                "summary": "summary.json",
                "rounds": "round_XX/ (round.json, raw.jsonl, logcat_raw.txt, events_all.jsonl, "
                          "phone_perf_all.jsonl, native_perf_all.jsonl, capture_stderr_tail.txt)",
            },
        }

    def _write_summary(self, summary):
        path = os.path.join(self.out_dir, "summary.json")
        write_json(path, summary)
        return path


class _RoundAbort(RuntimeError):
    pass


# ---------------------------------------------------------------- preflight etc.

def _device_checks(repo, args, cfg):
    """Read-only device/env checks shared by preflight and full run."""
    from_host = _host_imports(repo)
    adb_mod = from_host["adb"]
    devs = envlib.collect_adb_devices(repo)
    checks = []
    ok_adb = devs.get("rc") == 0
    checks.append({"name": "adb_devices", "ok": bool(ok_adb),
                   "detail": ("ok, %d device(s)" % len(devs.get("devices") or [])) if ok_adb
                   else ("adb devices -l failed: %s" % (devs.get("err") or "").strip()[:200])})
    sel = None
    try:
        sel = envlib.select_device(devs.get("devices") or [], serial=args.serial,
                                   model=args.model, allow_emulator=False)
        checks.append({"name": "device_select", "ok": True,
                       "detail": "%s (%s) via %s" % (sel.get("serial"), sel.get("model"),
                                                     sel.get("selection"))})
    except Exception as exc:  # noqa: BLE001
        checks.append({"name": "device_select", "ok": False, "detail": str(exc)})
    return devs, sel, checks


def _host_imports(repo):
    host = os.path.join(repo, "host")
    if host not in sys.path:
        sys.path.insert(0, host)
    import adb as adb_mod
    import session as session_mod  # noqa: F401
    import linkspeed as link_mod   # noqa: F401
    return {"adb": adb_mod, "session": session_mod, "linkspeed": link_mod}


def _admin_state(args):
    is_admin = envlib.is_admin()
    port = args.admin_port
    via = bool(args.via_admin)
    if port is None and via:
        port = DEFAULT_ADMIN_PORT
    ping = None
    ready = bool(is_admin)
    detail = "elevated process (admin)" if is_admin else "not elevated"
    if not is_admin and port:
        ping = envlib.admin_service_ping(port)
        ready = bool(is_admin or ping.get("ok"))
        detail = ("admin_service port %s: %s" % (
            port, "ok pid=%s" % ping.get("pid") if ping.get("ok") else (ping.get("error") or "unreachable")))
    elif not is_admin and args.allow_non_admin:
        ready = True
        detail = "not elevated, allowed by --allow-non-admin"
    return {"is_admin": is_admin, "admin_port": port, "via_admin": via,
            "service_ping": ping, "ready": ready, "detail": detail}


def cmd_preflight(args, repo, out_abs, cfg, extras, config_sha):
    from_host = _host_imports(repo)
    checks = []
    # repo / files
    host_ok = os.path.isfile(os.path.join(repo, "host", "session.py"))
    checks.append({"name": "repo", "ok": host_ok,
                   "detail": "%s (host/session.py %s)" % (repo, "found" if host_ok else "MISSING")})
    scene_mod_ok = all(hasattr(scenelib, n) for n in ("verify_visible", "restore_scene", "main"))
    checks.append({"name": "bench_modules", "ok": scene_mod_ok and statslib is not None and envlib is not None,
                   "detail": "env.py, scene.py, stats.py importable"})
    # device
    devs, sel, dchecks = _device_checks(repo, args, cfg)
    checks.extend(dchecks)
    # admin
    admin = _admin_state(args)
    if admin["is_admin"]:
        checks.append({"name": "admin", "ok": True, "severity": "info", "detail": admin["detail"]})
    elif admin["admin_port"]:
        checks.append({"name": "admin", "ok": bool(admin["ready"]),
                       "severity": "error" if not admin["ready"] else "info",
                       "detail": admin["detail"] + ("; full run will delegate via admin service"
                                                    if admin["ready"] else
                                                    "; start D:/probe_test/admin_service.py or run elevated")})
    else:
        checks.append({"name": "admin", "ok": False, "severity": "warn",
                       "detail": "not elevated and no --admin-port; full run needs an elevated shell or --admin-port 47123"})
    # env + apk/version
    env = None
    apk = None
    installed = None
    if sel is not None:
        adb_exe = envlib.adb_path(repo)
        adb = PinnedAdb(from_host["adb"].Adb(exe=adb_exe), sel["serial"])
        try:
            apk = envlib.read_apk_info(repo)
        except Exception as exc:  # noqa: BLE001
            apk = {"exists": False, "error": str(exc)}
        checks.append({"name": "apk", "ok": bool(apk.get("exists")),
                       "detail": "%s exists=%s version=%s code=%s size=%s" % (
                           apk.get("path"), apk.get("exists"), apk.get("version_name"),
                           apk.get("version_code"), apk.get("size"))})
        try:
            code, name = adb.installed_version(sel["serial"])
            installed = {"version_code": code, "version_name": name}
        except Exception as exc:  # noqa: BLE001
            installed = {"error": "%s: %s" % (type(exc).__name__, exc)}
        ic = installed.get("version_code")
        ac = apk.get("version_code")
        if ic is None or ac is None:
            checks.append({"name": "apk_version", "ok": True, "severity": "warn",
                           "detail": "could not compare versions (phone=%s repo=%s); will follow prepare_device rules"
                                     % (ic, ac)})
        elif ic < ac:
            checks.append({"name": "apk_version", "ok": True,
                           "detail": "phone has older %s (%s); runner will install repo APK %s (%s)"
                                     % (installed.get("version_name"), ic, apk.get("version_name"), ac)})
        elif ic == ac:
            checks.append({"name": "apk_version", "ok": True,
                           "detail": "phone already has versionCode %s (%s); no install needed%s"
                                     % (ic, installed.get("version_name"),
                                        " (reinstall forced)" if args.reinstall_apk else "")})
        elif args.allow_version_mismatch:
            checks.append({"name": "apk_version", "ok": True, "severity": "warn",
                           "detail": "phone has NEWER versionCode %s (%s) than repo APK %s; allowed by --allow-version-mismatch"
                                     % (ic, installed.get("version_name"), ac)})
        else:
            checks.append({"name": "apk_version", "ok": False,
                           "detail": "phone has NEWER versionCode %s (%s) than repo APK %s; "
                                     "prepare_device would NOT downgrade -- uninstall the app or pass --allow-version-mismatch"
                                     % (ic, installed.get("version_name"), ac)})
        # env snapshot (read-only; writes only when --out given)
        try:
            env = envlib.collect_env(repo, out_dir=out_abs, serial=sel["serial"], model=args.model,
                                     allow_emulator=False, admin_port=admin["admin_port"],
                                     devices=devs, apk=apk, notes=["preflight"])
            env["bench"] = {
                "runner": "tools/bench/run_p0.py", "runner_version": RUNNER_VERSION,
                "stage": "preflight", "config": cfg, "config_sha256": config_sha,
                "mode": args.mode, "scene": {"mode": args.mode, "seed": extras.get("seed", args.scene_seed)},
                "duration_s": args.duration, "warmup_s": args.warmup, "rounds": args.rounds,
                "admin": admin, "installed_app": installed, "run_dir": out_abs,
            }
            if out_abs:
                write_json(os.path.join(out_abs, "env.json"), env)
        except Exception as exc:  # noqa: BLE001
            checks.append({"name": "env_snapshot", "ok": False, "severity": "warn",
                           "detail": "%s: %s" % (type(exc).__name__, exc)})
        # display declared mode reachability
        try:
            disp = (env or {}).get("display") or {}
            vdd_decl = disp.get("vdd_declared") or {}
            sizes = [tuple(x) for x in (vdd_decl.get("sizes") or [])]
            rates = vdd_decl.get("rates") or []
            target = (cfg["width"], cfg["height"])
            size_ok = target in sizes
            hz_ok = cfg["hz"] in rates
            checks.append({"name": "vdd_declared_mode", "ok": bool(size_ok and hz_ok),
                           "severity": "info" if (size_ok and hz_ok) else "warn",
                           "detail": "requested %dx%d@%d; declared sizes=%d rates=%s%s"
                                     % (cfg["width"], cfg["height"], cfg["hz"], len(sizes), rates,
                                        "" if (size_ok and hz_ok) else
                                        " (host may add/restart the driver mode during apply_display)")})
        except Exception as exc:  # noqa: BLE001
            checks.append({"name": "vdd_declared_mode", "ok": True, "severity": "warn",
                           "detail": "could not inspect VDD table: %s" % exc})
        # keyguard status (read-only)
        try:
            rc, out = adb.shell(sel["serial"], "dumpsys window | grep isKeyguardShowing", timeout=15)
            checks.append({"name": "keyguard", "ok": True, "severity": "info",
                           "detail": (out or "").strip()[:120] or ("grep rc=%s (no line)" % rc)})
        except Exception as exc:  # noqa: BLE001
            checks.append({"name": "keyguard", "ok": True, "severity": "warn",
                           "detail": "%s: %s" % (type(exc).__name__, exc)})
    # out dir
    if args.out:
        checks.append({"name": "output_dir", "ok": bool(out_abs),
                       "detail": "%s (outside repo, created)" % out_abs})
    # config
    checks.append({"name": "config", "ok": True,
                   "detail": "sha256=%s mode=%s rounds=%d duration=%s warmup=%s (%s effective)"
                             % (config_sha[:16], args.mode, args.rounds, args.duration,
                                args.warmup, math.ceil(args.warmup / args.sample_interval) * args.sample_interval
                                if args.warmup > 0 else 0)})
    errors = [c for c in checks if not c.get("ok") and c.get("severity") != "warn"]
    warns = [c for c in checks if c.get("severity") == "warn" and not c.get("ok")]
    ok = not errors
    ready = ok and admin["ready"]
    result = {
        "schema": "droidextend.bench.p0.preflight/1",
        "runner_version": RUNNER_VERSION,
        "checked_at": iso_now(),
        "ok": ok,
        "ready_to_run": ready,
        "repo": repo,
        "out": out_abs,
        "mode": args.mode,
        "config_sha256": config_sha,
        "config": cfg,
        "device": {"serial": (sel or {}).get("serial"), "model": (sel or {}).get("model"),
                   "selection": sel, "installed_app": installed},
        "admin": admin,
        "checks": checks,
        "errors": [c["detail"] for c in errors],
        "warnings": [c["detail"] for c in warns],
        "env_summary": envlib.env_short_summary(env) if env else None,
        "next_command": None,
    }
    if ready:
        port = admin["admin_port"]
        cmd = ["python", "-B", os.path.join(BENCH_DIR, "run_p0.py"), "--repo", repo,
               "--mode", args.mode, "--rounds", str(args.rounds),
               "--duration", str(args.duration), "--warmup", str(args.warmup),
               "--out", out_abs or "<OUT_DIR>"]
        if args.serial:
            cmd += ["--serial", args.serial]
        if args.model != DEFAULT_MODEL:
            cmd += ["--model", args.model]
        if not admin["is_admin"] and port:
            cmd += ["--admin-port", str(port)]
        result["next_command"] = " ".join('"%s"' % c if " " in c else c for c in cmd)
    if out_abs:
        try:
            write_json(os.path.join(out_abs, "preflight.json"), result)
        except Exception:
            pass
    return result, (0 if ok else 2)


def cmd_dry_run(args, repo, out_abs, cfg, extras, config_sha):
    admin = _admin_state(args)
    interval = float(args.sample_interval)
    warmup_eff = math.ceil(args.warmup / interval) * interval if args.warmup > 0 else 0.0
    per_round = warmup_eff + float(args.duration) + 20.0
    est = 90.0 + float(args.rounds) * per_round + (0.0 if args.skip_link else 2 * float(args.link_seconds) + 10.0)
    plan = {
        "dry_run": True,
        "runner_version": RUNNER_VERSION,
        "repo": repo,
        "serial_arg": args.serial,
        "model": args.model,
        "device_policy": "explicit serial or model match; emulator devices are always refused",
        "out": out_abs or "(default outside repo, not created in dry-run)",
        "mode": args.mode,
        "scene": {"title_prefix": SCENE_TITLE_PREFIX, "anim": args.mode == "dynamic",
                  "seed": extras.get("seed", args.scene_seed),
                  "tolerance": extras.get("tolerance", args.scene_tolerance),
                  "require_monitor_exact": not args.no_monitor_exact},
        "session_cfg": cfg,
        "config_sha256": config_sha,
        "rounds": args.rounds,
        "duration_s": args.duration,
        "warmup_s": args.warmup,
        "warmup_effective_s": warmup_eff,
        "sample_interval_s": interval,
        "min_phone_windows": (DEFAULT_MIN_PHONE_WINDOWS if args.min_phone_windows is None
                              else args.min_phone_windows),
        "min_samples": (DEFAULT_MIN_SAMPLES if args.min_samples is None
                        else args.min_samples),
        "min_dxu1_reports": (DEFAULT_MIN_DXU1_REPORTS if args.min_dxu1_reports is None
                             else args.min_dxu1_reports),
        "validity_rules": validity_rules_doc(
            DEFAULT_MIN_PHONE_WINDOWS if args.min_phone_windows is None else args.min_phone_windows,
            DEFAULT_MIN_SAMPLES if args.min_samples is None else args.min_samples,
            DEFAULT_MIN_DXU1_REPORTS if args.min_dxu1_reports is None else args.min_dxu1_reports),
        "linkspeed": {"skipped": bool(args.skip_link), "seconds": args.link_seconds},
        "admin": admin,
        "estimate_seconds": round(est, 1),
        "steps": [
            "pin device by serial/model (never emulator-5554)",
            "measure USB link throughput (host/linkspeed.measure) before",
            "Session.apply_display(): extend virtual display right of primary",
            "launch scene.py pattern window on the virtual display rect; verify hwnd/rect/topmost/monitor/calibration pixels",
            "collect env.json",
            "per round: unlock -> force-stop/start app -> logcat -c -> start_stream -> warmup -> 2 s samples -> stop(restore_display=False)",
            "teardown: kill scene, stop session (restore_display=True), measure USB link after",
            "write env.json, config.json, round_XX/*, summary.json, run.log",
        ],
    }
    return plan


# -------------------------------------------------------------------- CLI/main

def build_parser():
    ap = argparse.ArgumentParser(
        prog="run_p0.py",
        description="DroidExtend stage-0 P0 baseline runner (extend 2560x1600@120, static/dynamic scene). "
                    "Does not fabricate data: writes raw samples + summary with explicit gaps.",
        formatter_class=argparse.ArgumentDefaultsHelpFormatter)
    ap.add_argument("--repo", default=DEFAULT_REPO if os.path.isdir(DEFAULT_REPO) else MAIN_REPO,
                    help="path to the DroidExtend 2.4.9 source/APK copy to benchmark")
    ap.add_argument("--serial", default=None,
                    help="adb serial to pin; default: auto-select the unique online device matching --model")
    ap.add_argument("--model", default=DEFAULT_MODEL, help="device model for auto selection")
    ap.add_argument("--mode", choices=("static", "dynamic"), default="static",
                    help="scene pattern: static or dynamic")
    ap.add_argument("--width", type=int, default=None, help="virtual display width (default: 2560)")
    ap.add_argument("--height", type=int, default=None, help="virtual display height (default: 1600)")
    ap.add_argument("--hz", type=int, default=None, help="virtual display refresh rate (default: 120)")
    ap.add_argument("--fps", type=int, default=None, help="capture/encode target fps (default: 120)")
    ap.add_argument("--rounds", type=int, default=DEFAULT_ROUNDS, help="number of measurement rounds")
    ap.add_argument("--duration", type=float, default=DEFAULT_DURATION,
                    help="measurement seconds per round (post-warmup)")
    ap.add_argument("--warmup", type=float, default=DEFAULT_WARMUP,
                    help="warmup seconds per round (rounded up to the 2 s sample grid)")
    ap.add_argument("--out", default=None,
                    help="output directory (must be outside the repo; default: <repo parent>/bench_runs/p0_<mode>_<stamp>)")
    ap.add_argument("--config-json", default=None,
                    help="JSON file overriding fixed main config keys (or {session:{...}, scene:{...}, sample_interval_s:...})")
    ap.add_argument("--admin-port", type=int, default=None,
                    help="elevation service port (e.g. 47123); self-checked in preflight; when non-elevated, full run delegates through it")
    ap.add_argument("--via-admin", action="store_true",
                    help="force delegation through the admin service (default port 47123)")
    ap.add_argument("--elevated-child", action="store_true", help=argparse.SUPPRESS)
    ap.add_argument("--preflight", action="store_true",
                    help="read-only checks (device/APK/admin/VDD mode/env); writes env.json+preflight.json when --out given")
    ap.add_argument("--dry-run", action="store_true", help="print the resolved plan and exit without touching anything")
    ap.add_argument("--allow-non-admin", action="store_true",
                    help="allow a full run in a non-elevated process (VDD attach will normally fail)")
    ap.add_argument("--allow-version-mismatch", action="store_true",
                    help="allow a phone app newer than the repo APK (prepare_device will not downgrade)")
    ap.add_argument("--reinstall-apk", action="store_true", help="force reinstall of the repo APK before rounds")
    ap.add_argument("--skip-link", action="store_true", help="skip USB link throughput probes")
    ap.add_argument("--link-seconds", type=float, default=DEFAULT_LINK_SECONDS,
                    help="seconds per USB link probe")
    ap.add_argument("--scene-seed", type=int, default=DEFAULT_SCENE_SEED, help="scene RNG seed")
    ap.add_argument("--scene-tolerance", type=float, default=DEFAULT_SCENE_TOLERANCE,
                    help="calibration pixel RGB tolerance for scene verification")
    ap.add_argument("--scene-timeout", type=float, default=DEFAULT_SCENE_TIMEOUT,
                    help="seconds to wait for the scene window to become visible")
    ap.add_argument("--no-monitor-exact", action="store_true",
                    help="only require the scene window to be on the virtual monitor, not exact rect equality")
    ap.add_argument("--sample-interval", type=float, default=DEFAULT_SAMPLE_INTERVAL,
                    help="host sample / warmup grid interval in seconds (P0 uses 2.0)")
    ap.add_argument("--min-phone-windows", type=int, default=DEFAULT_MIN_PHONE_WINDOWS,
                    help="minimum phone perf windows for a valid round (phone perf log is throttled ~10 s; default: 2)")
    ap.add_argument("--min-samples", type=int, default=DEFAULT_MIN_SAMPLES,
                    help="minimum capture samples for a valid round (default: 5)")
    ap.add_argument("--min-dxu1-reports", type=int, default=DEFAULT_MIN_DXU1_REPORTS,
                    help="minimum unique DXU1 client reports for a valid round (default: 5)")
    ap.add_argument("--start-timeout", type=float, default=DEFAULT_START_TIMEOUT,
                    help="seconds to wait for client+capture+first perf window after start_stream")
    ap.add_argument("--admin-timeout", type=float, default=DEFAULT_ADMIN_TIMEOUT,
                    help="timeout for a delegated admin-service run")
    ap.add_argument("--notes", default=None, help="free-form note recorded in env.json/config.json")
    return ap


def _resolve_paths(args):
    repo = os.path.abspath(os.path.expanduser(args.repo))
    if not os.path.isdir(repo):
        raise ValueError("--repo does not exist: %s" % repo)
    config_json = None
    if args.config_json:
        config_json = os.path.abspath(os.path.expanduser(args.config_json))
        if not os.path.isfile(config_json):
            raise ValueError("--config-json does not exist: %s" % config_json)
    out_abs = None
    if args.out:
        out_abs = envlib.validate_output_dir(args.out, repo)
    return repo, config_json, out_abs


def _default_out(repo, mode):
    parent = os.path.dirname(os.path.abspath(repo))
    base = os.path.join(parent, "bench_runs")
    if not parent or os.path.normcase(parent) == os.path.normcase(os.path.abspath(repo)):
        base = os.path.join(os.path.expanduser("~"), "droidextend_bench_runs")
    return os.path.join(base, "p0_%s_%s" % (mode, time.strftime("%Y%m%d-%H%M%S")))


def _build_config(args, config_json):
    cfg = dict(MAIN_SESSION_CONFIG)
    extras = {}
    notes = []
    if config_json:
        overrides, cextras = load_config_json(config_json)
        cfg.update(overrides)
        extras.update(cextras)
        if cextras.get("notes"):
            notes = list(cextras["notes"]) if isinstance(cextras["notes"], list) else [str(cextras["notes"])]
    if args.width is not None:
        cfg["width"] = args.width
    if args.height is not None:
        cfg["height"] = args.height
    if args.hz is not None:
        cfg["hz"] = args.hz
    if args.fps is not None:
        cfg["fps"] = args.fps
    if args.reinstall_apk:
        cfg["reinstall_apk"] = True
    if args.notes:
        notes.append(args.notes)
    if notes:
        extras["notes"] = notes
    cfg = validate_session_config(cfg)
    return cfg, extras


def _validate_cli_ranges(args):
    if not (1 <= args.rounds <= 50):
        raise ValueError("--rounds must be 1..50")
    if not (2.0 <= args.duration <= 600.0):
        raise ValueError("--duration must be 2..600 seconds")
    if not (0.0 <= args.warmup <= 120.0):
        raise ValueError("--warmup must be 0..120 seconds")
    if not (1.0 <= args.sample_interval <= 10.0):
        raise ValueError("--sample-interval must be 1..10 seconds")
    if args.sample_interval != 2.0:
        # P0 protocol fixes 2 s windows; allow but warn in run.log later.
        pass
    if not (2.0 <= args.link_seconds <= 60.0):
        raise ValueError("--link-seconds must be 2..60")
    if not (2.0 <= args.start_timeout <= 120.0):
        raise ValueError("--start-timeout must be 2..120")
    if not (3.0 <= args.scene_timeout <= 120.0):
        raise ValueError("--scene-timeout must be 3..120")
    if args.min_phone_windows is not None and args.min_phone_windows < 1:
        raise ValueError("--min-phone-windows must be >= 1")
    if args.min_samples is not None and args.min_samples < 1:
        raise ValueError("--min-samples must be >= 1")
    if args.min_dxu1_reports is not None and args.min_dxu1_reports < 1:
        raise ValueError("--min-dxu1-reports must be >= 1")


def _estimate_admin_timeout(args):
    interval = float(args.sample_interval)
    warmup_eff = math.ceil(args.warmup / interval) * interval if args.warmup > 0 else 0.0
    per_round = warmup_eff + float(args.duration) + 25.0
    est = 150.0 + float(args.rounds) * per_round + (0.0 if args.skip_link else 2 * float(args.link_seconds) + 15.0)
    return max(float(args.admin_timeout), est + 90.0)


def _build_child_argv(args, repo, config_json, out_abs):
    argv = [sys.executable, "-B", os.path.abspath(__file__)]
    argv += ["--repo", repo, "--model", args.model, "--mode", args.mode]
    if args.serial:
        argv += ["--serial", args.serial]
    if args.width is not None:
        argv += ["--width", str(args.width)]
    if args.height is not None:
        argv += ["--height", str(args.height)]
    if args.hz is not None:
        argv += ["--hz", str(args.hz)]
    if args.fps is not None:
        argv += ["--fps", str(args.fps)]
    argv += ["--rounds", str(args.rounds), "--duration", str(args.duration),
             "--warmup", str(args.warmup), "--out", out_abs]
    if config_json:
        argv += ["--config-json", config_json]
    if args.admin_port is not None:
        argv += ["--admin-port", str(args.admin_port)]
    if args.allow_non_admin:
        argv += ["--allow-non-admin"]
    if args.allow_version_mismatch:
        argv += ["--allow-version-mismatch"]
    if args.reinstall_apk:
        argv += ["--reinstall-apk"]
    if args.skip_link:
        argv += ["--skip-link"]
    argv += ["--link-seconds", str(args.link_seconds)]
    argv += ["--scene-seed", str(args.scene_seed)]
    argv += ["--scene-tolerance", str(args.scene_tolerance)]
    argv += ["--scene-timeout", str(args.scene_timeout)]
    if args.no_monitor_exact:
        argv += ["--no-monitor-exact"]
    argv += ["--sample-interval", str(args.sample_interval)]
    if args.min_phone_windows is not None:
        argv += ["--min-phone-windows", str(args.min_phone_windows)]
    if args.min_samples is not None:
        argv += ["--min-samples", str(args.min_samples)]
    if args.min_dxu1_reports is not None:
        argv += ["--min-dxu1-reports", str(args.min_dxu1_reports)]
    argv += ["--start-timeout", str(args.start_timeout)]
    argv += ["--admin-timeout", str(args.admin_timeout)]
    if args.notes:
        argv += ["--notes", args.notes]
    argv.append("--elevated-child")
    return argv


def delegate_via_admin(args, repo, config_json, out_abs):
    port = args.admin_port or DEFAULT_ADMIN_PORT
    ping = envlib.admin_service_ping(port)
    if not ping.get("ok"):
        print("[run_p0] admin service on port %s is not usable: %s" % (port, ping.get("error") or ping), file=sys.stderr)
        print("[run_p0] start it with: python D:/probe_test/admin_service.py --port %s  (or run this script from an elevated shell)" % port,
              file=sys.stderr)
        return 2
    child = _build_child_argv(args, repo, config_json, out_abs)
    timeout = _estimate_admin_timeout(args)
    print("[run_p0] not elevated: delegating via admin service 127.0.0.1:%s (timeout %.0fs)" % (port, timeout), flush=True)
    print("[run_p0] child: %s" % " ".join(('"%s"' % c if " " in c else c) for c in child), flush=True)
    resp = envlib.admin_service_run(port, child, cwd=repo, timeout=timeout)
    if not isinstance(resp, dict):
        print("[run_p0] admin service returned unexpected response: %r" % (resp,), file=sys.stderr)
        return 1
    out = resp.get("out") or ""
    err = resp.get("err") or ""
    if out:
        print(out.rstrip("\n"), flush=True)
    if err:
        print(err.rstrip("\n"), file=sys.stderr, flush=True)
    if not resp.get("ok"):
        print("[run_p0] admin service error: %s (ms=%s)" % (resp.get("error"), resp.get("ms")), file=sys.stderr)
        return 1
    rc = resp.get("rc")
    rc = int(rc) if isinstance(rc, int) else (0 if rc in (None, "0") else 1)
    print("[run_p0] delegated run finished rc=%s, artifacts in %s" % (rc, out_abs), flush=True)
    return rc


def main(argv=None):
    ap = build_parser()
    args = ap.parse_args(argv)
    try:
        _validate_cli_ranges(args)
        repo, config_json, out_abs = _resolve_paths(args)
        cfg, extras = _build_config(args, config_json)
    except Exception as exc:  # noqa: BLE001
        print("[run_p0] argument/config error: %s" % exc, file=sys.stderr)
        return 2
    config_sha = compute_config_hash(cfg)
    admin = _admin_state(args)

    # --dry-run: plan only, no device/display/paths touched
    if args.dry_run:
        plan = cmd_dry_run(args, repo, out_abs, cfg, extras, config_sha)
        print(json.dumps(plan, ensure_ascii=False, indent=2))
        return 0

    # --preflight: read-only checks; never delegates
    if args.preflight:
        result, rc = cmd_preflight(args, repo, out_abs, cfg, extras, config_sha)
        print(json.dumps(result, ensure_ascii=False, indent=2))
        print("[preflight] ok=%s ready_to_run=%s out=%s" % (
            result["ok"], result["ready_to_run"], out_abs), file=sys.stderr)
        return rc

    # full run: elevation / delegation
    elevated = envlib.is_admin()
    if not elevated and not args.elevated_child:
        if args.via_admin or args.admin_port is not None:
            if out_abs is None:
                out_abs = envlib.validate_output_dir(_default_out(repo, args.mode), repo)
            return delegate_via_admin(args, repo, config_json, out_abs)
        if not args.allow_non_admin:
            print("[run_p0] full run needs administrator rights (virtual display attach/detach).", file=sys.stderr)
            print("[run_p0] option A (root/admin shell): run this command from an elevated terminal.", file=sys.stderr)
            print("[run_p0] option B (normal shell, admin service): add --admin-port %d" % DEFAULT_ADMIN_PORT, file=sys.stderr)
            print("[run_p0]           (service: python D:/probe_test/admin_service.py --port %d)" % DEFAULT_ADMIN_PORT, file=sys.stderr)
            print("[run_p0] preflight and --dry-run work without elevation.", file=sys.stderr)
            return 2
    if args.elevated_child and not elevated:
        print("[run_p0] --elevated-child was requested but this process is not elevated", file=sys.stderr)
        return 2

    # create/lock the output directory for the real run
    if out_abs is None:
        try:
            out_abs = envlib.validate_output_dir(_default_out(repo, args.mode), repo)
        except Exception as exc:  # noqa: BLE001
            print("[run_p0] cannot create output dir: %s" % exc, file=sys.stderr)
            return 2
    try:
        devs, sel, checks = _device_checks(repo, args, cfg)
    except Exception as exc:  # noqa: BLE001
        print("[run_p0] device check failed: %s: %s" % (type(exc).__name__, exc), file=sys.stderr)
        return 2
    if sel is None:
        print("[run_p0] no usable phone: %s" % "; ".join(c["detail"] for c in checks if not c["ok"]),
              file=sys.stderr)
        return 2
    # version guard: a newer phone app cannot be downgraded by prepare_device
    if not args.allow_version_mismatch:
        try:
            host = _host_imports(repo)
            adb_exe = envlib.adb_path(repo)
            adb = PinnedAdb(host["adb"].Adb(exe=adb_exe), sel["serial"])
            apk = envlib.read_apk_info(repo)
            ic, iname = adb.installed_version(sel["serial"])
            ac = apk.get("version_code")
            if ic is not None and ac is not None and ic > ac:
                print("[run_p0] refusing: phone has newer versionCode %s (%s) than repo APK %s; "
                      "uninstall the app or pass --allow-version-mismatch"
                      % (ic, iname, ac), file=sys.stderr)
                return 2
        except Exception as exc:  # noqa: BLE001
            print("[run_p0] WARN version check failed: %s: %s" % (type(exc).__name__, exc), file=sys.stderr)

    runner = Runner(args, out_abs, repo, cfg, extras, sel["serial"], sel.get("model") or args.model, sel)
    runner.devices = devs
    rc = runner.run()
    # Keep the process exit deterministic even if host threads (pump/server/touch)
    # linger; all files and logs were flushed/closed by Runner.run().
    try:
        sys.stdout.flush()
        sys.stderr.flush()
    except Exception:
        pass
    os._exit(rc)


if __name__ == "__main__":
    sys.exit(main())
