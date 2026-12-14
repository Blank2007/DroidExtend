"""Synthetic-data tests for the Stage-0 P0 bench statistics and runner rules.

No phone, no display, no host session and no network are touched: every number
comes from synthetic logcat lines / samples built in this file.  Covers:

* percentile methods (nearest-rank vs app-aligned Java rounding vs floor)
* summarize / noise_floor (A/A noise floor, MDE = max(2*SD, floor))
* logcat/native parsers against the real 2.4.9 field names (perf, handshake)
* build_run_metrics + headline_metrics on a synthetic 10 x 2 s round
* invalid-round rules and filtering, aggregate over valid rounds only
* summary.json schema assembled by the real Runner._build_summary
* runner guards: PinnedAdb, fixed main config, config hash, CLI overrides
"""
from __future__ import annotations

import json
import math
import os
import shutil
import sys
import tempfile
import unittest

_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
_BENCH = os.path.join(_ROOT, "tools", "bench")
if _BENCH not in sys.path:
    sys.path.insert(0, _BENCH)

import run_p0  # noqa: E402
import stats as stats_mod  # noqa: E402


# --------------------------------------------------------------- synthetic data

P50 = [12.0, 14.0, 16.0, 18.0, 20.0, 16.0, 14.0, 16.0, 18.0, 22.0]
P90 = [20.0, 22.0, 25.0, 26.0, 28.0, 24.0, 22.0, 24.0, 26.0, 30.0]
PMAX = [30.0, 32.0, 35.0, 38.0, 40.0, 36.0, 33.0, 35.0, 37.0, 42.0]
DXU1_LAT = [14, 16, 16, 18, 20]
DXU1_RECV = [119, 120, 120, 119, 120]
DXU1_SHOWN = [118, 119, 119, 120, 120]
DXU1_KBPS = [41000, 41000, 41000, 41000, 41000]
CAP_FPS = [118.0, 119.0, 120.0, 120.0, 120.0, 120.0, 120.0, 120.0, 120.0, 120.0]
HOST_FPS = [120.0] * 10
HOST_MBPS = [40.0] * 10
# sample index -> DXU1 report index (sample 1 repeats report 0 to test dedupe)
DXU1_EMBED = {0: 0, 1: 0, 2: 1, 3: 2, 4: 3, 5: 4}


def _prefix(msg, ts="12-15 00:10:00.123"):
    return "%s  1234  1234 I DroidExtend: %s" % (ts, msg)


def _phone_line(p50=16, p90=22, pmax=35, fps=120, mbps=41.0, dropped_out=0,
                skipped=0, net=3, dec=5, iq=1, codec=2, samples=240,
                dropping=False):
    line = _prefix(
        "perf fps=%d mbps=%.2f latency_p50_ms=%d latency_p90_ms=%d latency_max_ms=%d "
        "dropped_out=%d skipped=%d net_ms=%d dec_ms=%d iq_ms=%d codec_ms=%d samples=%d"
        % (fps, mbps, p50, p90, pmax, dropped_out, skipped, net, dec, iq, codec, samples))
    if dropping:
        line += " (dropped decoded frames)"
    return line


def _native_line(fps=118.0, mbps=39.5, enc_p50=2.0, enc_p90=5.0, enc_max=9.0,
                 acq=1.0, repeats_run=0, repeats_max=0, dropped=0, dropped_max=0):
    return ("perf fps=%.1f mbps=%.2f enc_p50=%.1f enc_p90=%.1f enc_max=%.1f "
            "acq_gap_p50=%.1f repeats=%d(%d) dropped=%d(%d)"
            % (fps, mbps, enc_p50, enc_p90, enc_max, acq, repeats_run, repeats_max,
               dropped, dropped_max))


def build_synthetic_round(extra_events=None, dropped_out=None, skipped=None,
                          dropping_index=None, native_drop=None,
                          dxu1_only=False, samples_per_window=240,
                          dxu1_embed=None, dropping_indices=None):
    """Build (samples, phone_perf, native_perf, events) for one 20 s round."""
    dropped_out = list(dropped_out) if dropped_out is not None else [0] * 10
    skipped = list(skipped) if skipped is not None else [0] * 10
    phone_perf = []
    for i in range(10):
        phone_perf.append(stats_mod.parse_phone_perf(_phone_line(
            p50=P50[i], p90=P90[i], pmax=PMAX[i], fps=120, mbps=41.0,
            dropped_out=dropped_out[i], skipped=skipped[i],
            samples=samples_per_window,
            dropping=((dropping_index is not None and i == dropping_index)
                      or (dropping_indices is not None and i in dropping_indices)))))

    event_msgs = [
        "handshake 2560x1600@120 skew=1234us note=",
        "first frame rendered to the surface",
        "decoder uses hardware codec c2.qti.avc.decoder",
        "decoder input queue full, waiting for it to drain",
    ] + list(extra_events or [])
    events = []
    for msg in event_msgs:
        parsed = stats_mod.parse_logcat_line(_prefix(msg))
        assert parsed["kind"] == "event", "not an event: %r" % (msg,)
        events.append(parsed["event"])

    native = []
    for i in range(4):
        d = 0
        if native_drop is not None:
            d = native_drop[i]
        native.append(stats_mod.parse_native_perf(
            _native_line(dropped=d, dropped_max=d)))

    samples = []
    embed = DXU1_EMBED if dxu1_embed is None else dxu1_embed
    for i in range(10):
        client = None
        if i in embed:
            idx = embed[i]
            client = {
                "stats": {
                    "recv_fps": DXU1_RECV[idx], "shown_fps": DXU1_SHOWN[idx],
                    "kbps": DXU1_KBPS[idx], "latency_ms": DXU1_LAT[idx],
                },
                "at_epoch": 1700000000.0 + idx * 4.0,
            }
        if dxu1_only and i == 5:
            client = None
        samples.append({
            "sample_kind": "window",
            "elapsed_s": 2.0 * (i + 1),
            "local_epoch": 1700000000.0 + 2.0 * (i + 1),
            "capture_fps": CAP_FPS[i],
            "capture_fps_cumulative": 119.8,
            "host": {"fps": HOST_FPS[i], "mbps": HOST_MBPS[i]},
            "client": client,
            "capture": {"frames": 240 * (i + 1), "bytes": 300000 * (i + 1), "dropped": 0},
            "backend_used": "native",
            "stream_fps": 120,
        })
    if dxu1_only:
        # A DXU1 report that arrived between two 2 s snapshots: the runner
        # appends it as a dxu1_only sample; it must still be counted once.
        samples.append({
            "sample_kind": "dxu1_only",
            "elapsed_s": 20.0,
            "local_epoch": 1700000019.0,
            "capture_fps": None,
            "capture_fps_cumulative": None,
            "host": None,
            "capture": None,
            "client": {
                "stats": {
                    "recv_fps": DXU1_RECV[4], "shown_fps": DXU1_SHOWN[4],
                    "kbps": DXU1_KBPS[4], "latency_ms": DXU1_LAT[4],
                },
                "at_epoch": 1700000000.0 + 4 * 4.0,
            },
            "backend_used": "native",
            "stream_fps": 120,
        })
    return samples, phone_perf, native, events


def build_synthetic_metrics(**kw):
    samples, phone, native, events = build_synthetic_round(**kw)
    return stats_mod.build_run_metrics(samples, phone_perf=phone,
                                       native_perf=native, events=events)


def make_round(idx, ok=True, p50=None, p90=None, pmax=None, cfps=None,
               recv=None, shown=None, mbps=None, error=None, reasons=None,
               resync=0, dropped_out=0, dropped_windows=0, frames=2400,
               gross=False, **over):
    drop_rate = (float(dropped_out) / float(frames)) if frames else None
    bt = {
        "clock_resync": int(resync),
        "dropped_out_delta": int(dropped_out),
        "dropped_windows": int(dropped_windows),
        "phone_perf_windows": 10,
        "frames_in_windows": int(frames) if frames else None,
        "drop_rate": drop_rate,
        "dropped_windows_ratio": (float(dropped_windows) / 10.0),
        "max_drop_frames": 60,
        "max_drop_rate": 0.02,
        "gross": bool(gross),
    }
    base = {
        "round": idx,
        "ok": ok,
        "invalid": not ok,
        "invalid_reasons": list(reasons or ([] if ok else ["event:behind=1"])),
        "error": error if error is not None else (None if ok else "event:behind=1"),
        "warnings": [],
        "duration_s": 20.0,
        "measure_span_s": 20.1,
        "warmup_s": 5.0,
        "warmup_effective_s": 6.0,
        "boundary_source": "phone_perf_window_boundary",
        "backend_used": "native",
        "stream_fps": 120,
        "scene": {
            "ok": True, "verified": True, "hwnd": 1000 + idx,
            "rect": {"left": 0, "top": 0, "right": 2560, "bottom": 1600},
            "monitor": {"left": 0, "top": 0, "right": 2560, "bottom": 1600},
            "monitor_primary": False, "pixel_ok": True, "error": None,
        },
        "scene_at_start": {"ok": True, "verified": True},
        "scene_at_end": {"ok": True, "verified": True},
        "handshake": {"kind": "handshake", "width": 2560, "height": 1600,
                      "fps": 120, "skew_us": 1234, "note": ""},
        "unlock": {"ok": True, "attempts": 1, "method": "keyguard_false"},
        "samples": 10,
        "window_samples": 10,
        "phone_windows": 10,
        "native_windows": 4,
        "dxu1_reports": 5,
        "events_window": 4,
        "anomalies": [],
        "headline": {
            "old_latency_p50_ms": p50,
            "old_latency_p90_ms": p90,
            "old_latency_p99_ms": None,
            "old_latency_max_ms": pmax,
            "capture_fps_mean": cfps,
            "client_recv_fps_mean": recv,
            "client_shown_fps_mean": shown,
            "host_mbps_mean": mbps,
            "phone_perf_windows": 10,
            "client_reports": 5,
            "dropped_out": int(dropped_out),
            "dropped_out_rate": drop_rate,
            "dropped_windows": int(dropped_windows),
            "hard_events": 0,
            "soft_events": int(resync),
            "invalid_events": 0,
            "fresh_ratio": None,
            "true_present_p50_ms": None,
        },
        "baseline_tolerated": bt,
        "old_latency": {
            "p50_ms": p50, "p90_ms": p90, "p99_ms": None, "max_ms": pmax,
            "mean_ms": None if p50 is None else p50 + 0.5,
            "p50_source": "median of unique 2 s DXU1 latency_p50 reports (run-level median)",
            "p90_source": "median of logcat perf window latency_p90_ms",
            "max_source": "max of logcat perf window latency_max_ms",
            "p99_gap": "existing Android instrumentation emits only p50/p90/max; P1",
            "dxu1_p50": {"n": 5, "p50": p50, "mean": None},
        },
        "files": {
            "round": "round_%02d/round.json" % idx,
            "raw_samples": "round_%02d/raw.jsonl" % idx,
            "logcat_raw": "round_%02d/logcat_raw.txt" % idx,
            "events_all": "round_%02d/events_all.jsonl" % idx,
            "phone_perf_all": "round_%02d/phone_perf_all.jsonl" % idx,
            "native_perf_all": "round_%02d/native_perf_all.jsonl" % idx,
            "capture_stderr_tail": "round_%02d/capture_stderr_tail.txt" % idx,
        },
    }
    base.update(over)
    return base


def build_summary_rounds():
    """4 valid rounds + 1 invalid round with extreme values (must be excluded).

    Baseline-tolerated counters mirror a real P0 static run: clock_resync is a
    soft event, low-rate dropped_out is tolerated; the invalid round carries a
    gross drop count (500/1200, 41.7%) and must not leak into aggregate metrics.
    """
    return [
        make_round(1, True, p50=16.0, p90=25.0, pmax=42.0, cfps=119.7,
                   recv=119.6, shown=119.2, mbps=40.0,
                   resync=3, dropped_out=11, dropped_windows=5, frames=1800),
        make_round(2, True, p50=17.0, p90=26.0, pmax=43.0, cfps=119.8,
                   recv=119.7, shown=119.3, mbps=40.5,
                   resync=7, dropped_out=18, dropped_windows=7, frames=1900),
        make_round(3, False, p50=9999.0, p90=9999.0, pmax=9999.0, cfps=1.0,
                   recv=1.0, shown=1.0, mbps=1.0,
                   error="scene_not_visible: not verified",
                   reasons=["event:behind=1", "anomaly:capture_dead"],
                   resync=6, dropped_out=500, dropped_windows=10, frames=1200,
                   gross=True),
        make_round(4, True, p50=18.0, p90=27.0, pmax=44.0, cfps=119.9,
                   recv=119.8, shown=119.4, mbps=41.0,
                   resync=4, dropped_out=10, dropped_windows=6, frames=1850),
        make_round(5, True, p50=19.0, p90=28.0, pmax=45.0, cfps=120.0,
                   recv=119.9, shown=119.5, mbps=41.5,
                   resync=5, dropped_out=11, dropped_windows=5, frames=1750),
    ]


def make_runner(out_dir):
    args = run_p0.build_parser().parse_args([
        "--repo", _ROOT, "--out", out_dir, "--rounds", "5",
        "--duration", "20", "--warmup", "5", "--mode", "static",
    ])
    cfg = run_p0.validate_session_config(dict(run_p0.MAIN_SESSION_CONFIG))
    return run_p0.Runner(args, out_dir, _ROOT, cfg, {}, "d1de99c4", "24091RPADC",
                         {"serial": "d1de99c4", "model": "24091RPADC",
                          "selection": "model match '24091RPADC' (no emulator)"})


# ---------------------------------------------------------------------- tests

class TestPercentiles(unittest.TestCase):
    def test_nearest_rank_small_list(self):
        vals = [10, 20, 30, 40]
        nr = stats_mod.percentile_nearest_rank
        self.assertEqual(nr(vals, 0), 10.0)
        self.assertEqual(nr(vals, 25), 10.0)   # rank ceil(1.00)=1 -> 10
        self.assertEqual(nr(vals, 50), 20.0)   # rank ceil(2.00)=2 -> 20
        self.assertEqual(nr(vals, 75), 30.0)   # rank ceil(3.00)=3 -> 30
        self.assertEqual(nr(vals, 90), 40.0)   # rank ceil(3.60)=4 -> 40
        self.assertEqual(nr(vals, 99), 40.0)   # rank ceil(3.96)=4 -> 40
        self.assertEqual(nr(vals, 100), 40.0)

    def test_nearest_rank_sorts_and_clamps(self):
        nr = stats_mod.percentile_nearest_rank
        self.assertEqual(nr([40, 10, 30, 20], 50), 20.0)
        self.assertEqual(nr([40, 10, 30, 20], -10), 10.0)
        self.assertEqual(nr([40, 10, 30, 20], 250), 40.0)
        ten = list(range(1, 11))
        self.assertEqual(nr(ten, 10), 1.0)     # rank ceil(1)=1
        self.assertEqual(nr(ten, 50), 5.0)     # rank ceil(5)=5
        self.assertEqual(nr(ten, 90), 9.0)     # rank ceil(9)=9
        self.assertEqual(nr(ten, 99), 10.0)    # rank ceil(9.9)=10
        self.assertEqual(nr(ten, 91), 10.0)    # rank ceil(9.1)=10
        self.assertEqual(nr(ten, 89), 9.0)     # rank ceil(8.9)=9

    def test_nearest_rank_empty_and_non_finite(self):
        nr = stats_mod.percentile_nearest_rank
        self.assertIsNone(nr([], 50))
        self.assertIsNone(nr(None, 50))
        self.assertIsNone(nr([None, "bad"], 50))
        # NaN/inf are dropped; one valid value survives
        self.assertEqual(nr([float("nan"), 7, float("inf")], 50), 7.0)

    def test_nearest_rank_differs_from_app_and_floor(self):
        ten = list(range(1, 11))
        # app: sorted[floor((n-1)*p/100 + 0.5)]; floor: sorted[floor((n-1)*p/100)]
        self.assertEqual(stats_mod.percentile_app(ten, 50), 6.0)
        self.assertEqual(stats_mod.percentile_nearest_rank(ten, 50), 5.0)
        self.assertEqual(stats_mod.percentile_floor(ten, 50), 5.0)
        # n=10: app p90 index floor(9*0.9+0.5)=8 -> 9th value (9.0), same as
        # nearest-rank ceil(0.9*10)=9 -> 9.0; only p99 reaches the 10th value.
        self.assertEqual(stats_mod.percentile_app(ten, 90), 9.0)
        self.assertEqual(stats_mod.percentile_nearest_rank(ten, 90), 9.0)
        self.assertEqual(stats_mod.percentile_app(ten, 95), 10.0)
        self.assertEqual(stats_mod.percentile_nearest_rank(ten, 95), 10.0)
        self.assertEqual(stats_mod.percentile_app(ten, 99), 10.0)
        self.assertEqual(stats_mod.percentile_nearest_rank(ten, 99), 10.0)

    def test_java_round_half_up(self):
        # Java Math.round is floor(x + 0.5); Python round() is banker's rounding.
        self.assertEqual(stats_mod.round_half_up(0.5), 1)
        self.assertEqual(stats_mod.round_half_up(1.5), 2)
        self.assertEqual(stats_mod.round_half_up(2.5), 3)
        self.assertEqual(round(0.5), 0)
        self.assertEqual(round(2.5), 2)
        ten = list(range(1, 11))
        # (n-1)*0.5 = 4.5: Java rounds to 5 -> 6th value; Python round would give 4.
        self.assertEqual(stats_mod.percentile_app(ten, 50), 6.0)

    def test_summarize_values_and_schema(self):
        s = stats_mod.summarize([10, 20, 30, 40])
        self.assertEqual(s["n"], 4)
        self.assertAlmostEqual(s["mean"], 25.0)
        self.assertAlmostEqual(s["sd"], math.sqrt(500.0 / 3.0))
        self.assertAlmostEqual(s["cv"], math.sqrt(500.0 / 3.0) / 25.0)
        self.assertAlmostEqual(s["cv_pct"], s["cv"] * 100.0)
        self.assertEqual(s["min"], 10.0)
        self.assertEqual(s["max"], 40.0)
        self.assertEqual(s["range"], 30.0)
        # app p50 on n=4: idx floor(3*0.5+0.5)=2 -> 30; nearest-rank p50 -> 20
        self.assertEqual(s["p50"], 30.0)
        self.assertEqual(s["p50_nr"], 20.0)
        self.assertEqual(s["p90"], 40.0)
        self.assertEqual(s["p90_nr"], 40.0)
        self.assertEqual(s["p99"], 40.0)
        self.assertEqual(s["p99_nr"], 40.0)
        expected_keys = {
            "n", "mean", "sd", "cv", "cv_pct", "min", "max", "range",
            "p50", "p90", "p99", "p50_nr", "p90_nr", "p99_nr",
        }
        self.assertEqual(set(s.keys()), expected_keys)

    def test_summarize_empty_single_and_filtered(self):
        empty = stats_mod.summarize([])
        self.assertEqual(empty["n"], 0)
        for k in ("mean", "sd", "cv", "cv_pct", "min", "max", "range",
                  "p50", "p90", "p99", "p50_nr", "p90_nr", "p99_nr"):
            self.assertIsNone(empty[k], k)
        one = stats_mod.summarize([7])
        self.assertEqual(one["n"], 1)
        self.assertEqual(one["mean"], 7.0)
        self.assertIsNone(one["sd"])
        self.assertIsNone(one["cv"])
        self.assertEqual(one["p50"], 7.0)
        self.assertEqual(one["p99"], 7.0)
        self.assertEqual(one["p99_nr"], 7.0)
        # None / NaN / inf / strings are ignored before statistics
        dirty = stats_mod.summarize([None, 10, "x", float("nan"), 20, float("inf"), 30])
        self.assertEqual(dirty["n"], 3)
        self.assertEqual(dirty["p50_nr"], 20.0)
        self.assertEqual(dirty["p99_nr"], 30.0)


class TestNoiseFloor(unittest.TestCase):
    def test_constant_values_use_floor(self):
        nf = stats_mod.noise_floor([10, 10, 10], mde_floor=1.0)
        self.assertEqual(nf["n"], 3)
        self.assertEqual(nf["sd"], 0.0)
        self.assertEqual(nf["mde"], 1.0)
        self.assertEqual(nf["mde_floor"], 1.0)
        self.assertEqual(nf["mde_rule"], "max(2 * sample_SD, mde_floor)")
        self.assertEqual(nf["sd_method"], "sample (n-1)")

    def test_sd_wins_when_larger_than_floor(self):
        # [10, 12, 14]: sample SD = 2.0 -> MDE = 4.0
        nf = stats_mod.noise_floor([10, 12, 14], mde_floor=0.0)
        self.assertAlmostEqual(nf["sd"], 2.0)
        self.assertAlmostEqual(nf["mde"], 4.0)
        nf2 = stats_mod.noise_floor([10, 12, 14], mde_floor=1.0)
        self.assertAlmostEqual(nf2["mde"], 4.0)
        self.assertEqual(nf2["mde_floor"], 1.0)

    def test_floor_wins_when_larger_than_sd(self):
        # [10, 11, 12]: sample SD = 1.0 -> 2*SD = 2.0, floor 5.0 -> 5.0
        nf = stats_mod.noise_floor([10, 11, 12], mde_floor=5.0)
        self.assertAlmostEqual(nf["sd"], 1.0)
        self.assertAlmostEqual(nf["mde"], 5.0)
        # floor 0 for non-latency metrics: MDE = 2*SD
        nf0 = stats_mod.noise_floor([10, 11, 12], mde_floor=0.0)
        self.assertAlmostEqual(nf0["mde"], 2.0)

    def test_single_and_empty(self):
        one = stats_mod.noise_floor([10], mde_floor=1.0)
        self.assertIsNone(one["sd"])
        self.assertEqual(one["mde"], 1.0)
        one0 = stats_mod.noise_floor([10], mde_floor=0.0)
        self.assertEqual(one0["mde"], 0.0)
        empty = stats_mod.noise_floor([], mde_floor=1.0)
        self.assertEqual(empty["n"], 0)
        self.assertIsNone(empty["sd"])
        self.assertEqual(empty["mde"], 1.0)

    def test_default_floor_is_one_ms(self):
        nf = stats_mod.noise_floor([20, 20, 20])
        self.assertEqual(nf["mde"], 1.0)
        self.assertEqual(nf["mde_floor"], 1.0)


class TestParsers(unittest.TestCase):
    def test_parse_phone_perf_real_2_4_9_fields(self):
        line = _phone_line(p50=16, p90=22, pmax=35, fps=120, mbps=41.2,
                           dropped_out=3, skipped=1, net=4, dec=6, iq=2,
                           codec=7, samples=120)
        p = stats_mod.parse_phone_perf(line)
        self.assertIsNotNone(p)
        self.assertEqual(p["source"], "phone")
        self.assertEqual(p["fps"], 120.0)
        self.assertEqual(p["mbps"], 41.2)
        self.assertEqual(p["latency_p50_ms"], 16.0)
        self.assertEqual(p["latency_p90_ms"], 22.0)
        self.assertEqual(p["latency_max_ms"], 35.0)
        self.assertEqual(p["dropped_out"], 3)
        self.assertEqual(p["skipped"], 1)
        self.assertEqual(p["net_ms"], 4.0)
        self.assertEqual(p["dec_ms"], 6.0)
        self.assertEqual(p["iq_ms"], 2.0)
        self.assertEqual(p["codec_ms"], 7.0)
        self.assertEqual(p["samples"], 120)
        self.assertFalse(p["dropped_flag"])

    def test_parse_phone_perf_dropped_flag(self):
        p = stats_mod.parse_phone_perf(_phone_line(dropping=True))
        self.assertTrue(p["dropped_flag"])
        self.assertFalse(stats_mod.parse_phone_perf(_phone_line(dropping=False))["dropped_flag"])

    def test_parse_phone_perf_rejects_garbage(self):
        self.assertIsNone(stats_mod.parse_phone_perf(""))
        self.assertIsNone(stats_mod.parse_phone_perf("hello world"))
        self.assertIsNone(stats_mod.parse_phone_perf("fps=120 mbps=40"))

    def test_parse_native_perf_real_fields(self):
        p = stats_mod.parse_native_perf(_native_line(
            fps=118.5, mbps=39.5, enc_p50=2.0, enc_p90=5.0, enc_max=9.0,
            acq=1.5, repeats_run=2, repeats_max=4, dropped=1, dropped_max=3))
        self.assertIsNotNone(p)
        self.assertEqual(p["source"], "native")
        self.assertEqual(p["fps"], 118.5)
        self.assertEqual(p["mbps"], 39.5)
        self.assertEqual(p["enc_p50_ms"], 2.0)
        self.assertEqual(p["enc_p90_ms"], 5.0)
        self.assertEqual(p["enc_max_ms"], 9.0)
        self.assertEqual(p["acq_gap_p50_ms"], 1.5)
        self.assertEqual(p["repeats_run"], 2)
        self.assertEqual(p["repeats_max"], 4)
        self.assertEqual(p["dropped"], 1)
        self.assertEqual(p["dropped_max"], 3)

    def test_parse_logcat_handshake_real_format(self):
        # StreamClient.java:346 emits ... skew=<us>us note=<note>
        r = stats_mod.parse_logcat_line(_prefix("handshake 2560x1600@120 skew=1234us note="))
        self.assertEqual(r["kind"], "event")
        ev = r["event"]
        self.assertEqual(ev["kind"], "handshake")
        self.assertEqual(ev["width"], 2560)
        self.assertEqual(ev["height"], 1600)
        self.assertEqual(ev["fps"], 120)
        self.assertEqual(ev["skew_us"], 1234)
        self.assertEqual(ev["note"], "")
        ev2 = stats_mod.parse_event("handshake 2560x1600@120 skew=-987us note=warm")
        self.assertEqual(ev2["kind"], "handshake")
        self.assertEqual(ev2["skew_us"], -987)
        self.assertEqual(ev2["note"], "warm")
        # legacy form without the "us" suffix still parses
        ev3 = stats_mod.parse_event("handshake 1920x1080@60 skew=42 note=x")
        self.assertEqual(ev3["kind"], "handshake")
        self.assertEqual(ev3["skew_us"], 42)
        self.assertEqual(ev3["note"], "x")

    def test_parse_event_kinds(self):
        cases = {
            "behind (backlog 3 frames), asking the host for a keyframe": "behind",
            "clock fix: frames arrived 120.0 ms late": "clock_fix",
            "clock fix (early): frames arrived 3.0 ms late": "clock_fix_early",
            "clock resync: the two clocks drifted 5.0 ms": "clock_resync",
            "first frame rendered to the surface": "first_frame",
            "decoder input queue full, waiting for it to drain": "input_queue_full",
            "no surface yet, dropping frames": "no_surface",
            "first access unit has no SPS/PPS yet, asking for a keyframe": "no_sps_pps",
            "decoder configure FAILED for 2560x1600": "decoder_configure_failed",
            "decoder configured video/avc 2560x1600": "decoder_configured",
            "decoder candidates: c2.qti.avc.decoder": "decoder_candidates",
            "decoder uses hardware codec c2.qti.avc.decoder": "decoder_hw",
            "decoder output format: 2560x1600": "decoder_output_format",
        }
        for msg, kind in cases.items():
            ev = stats_mod.parse_event(_prefix(msg))
            self.assertIsNotNone(ev, msg)
            self.assertEqual(ev["kind"], kind, msg)
        behind = stats_mod.parse_event(_prefix(
            "behind (backlog 3 frames), asking the host for a keyframe"))
        self.assertEqual(behind["reason"], "backlog 3 frames")
        self.assertIn("behind", stats_mod.INVALID_EVENT_KINDS)
        self.assertIn("input_queue_full", stats_mod.WARN_EVENT_KINDS)
        self.assertNotIn("input_queue_full", stats_mod.INVALID_EVENT_KINDS)

    def test_parse_logcat_line_other(self):
        r = stats_mod.parse_logcat_line(_prefix("some unrelated diagnostic"))
        self.assertEqual(r["kind"], "other")
        self.assertEqual(r["text"], "some unrelated diagnostic")


class TestBuildRunMetrics(unittest.TestCase):
    def test_synthetic_round_metrics(self):
        m = build_synthetic_metrics()
        self.assertEqual(m["samples"]["count"], 10)
        self.assertEqual(m["samples"]["duration_s"], 20.0)
        self.assertEqual(m["samples"]["interval_s"], 2.0)

        # capture: 10 x 2 s deltas, mean 119.7, min 118; cumulative 119.8
        self.assertEqual(m["capture"]["fps"]["n"], 10)
        self.assertAlmostEqual(m["capture"]["fps"]["mean"], 119.7)
        self.assertEqual(m["capture"]["fps"]["min"], 118.0)
        self.assertEqual(m["capture"]["fps"]["p50"], 120.0)
        self.assertEqual(m["capture"]["frames_total"], 2400)
        self.assertEqual(m["capture"]["bytes_total"], 3000000)

        # host
        self.assertEqual(m["host"]["fps"]["n"], 10)
        self.assertAlmostEqual(m["host"]["fps"]["mean"], 120.0)
        self.assertAlmostEqual(m["host"]["mbps"]["mean"], 40.0)

        # client: 5 unique DXU1 reports; duplicate at_epoch deduped
        self.assertEqual(m["client"]["report_count"], 5)
        self.assertAlmostEqual(m["client"]["recv_fps"]["mean"], 119.6)
        self.assertEqual(m["client"]["recv_fps"]["min"], 119.0)
        self.assertAlmostEqual(m["client"]["shown_fps"]["mean"], 119.2)
        self.assertEqual(m["client"]["shown_fps"]["min"], 118.0)
        self.assertAlmostEqual(m["client"]["mbps"]["mean"], 41.0)
        self.assertIsNone(m["client"]["fresh_ratio"])
        self.assertIsNotNone(m["client"]["fresh_ratio_gap"])

        # phone perf windows
        pp = m["phone_perf"]
        self.assertEqual(pp["window_count"], 10)
        self.assertEqual(pp["frames_in_windows"], 2400)
        self.assertEqual(pp["dropped_out_delta"], 0)
        self.assertEqual(pp["skipped_delta"], 0)
        self.assertEqual(pp["dropped_windows"], 0)
        self.assertEqual(pp["net_ms"]["p50"], 3.0)
        self.assertEqual(pp["iq_ms"]["p50"], 1.0)
        self.assertEqual(pp["dec_ms"]["p50"], 5.0)
        self.assertEqual(pp["codec_ms"]["p50"], 2.0)

        # old latency: p50 = median of unique DXU1 reports; p90 = median of
        # per-window p90; max = max of per-window max; p99 is a documented gap.
        ol = m["old_latency"]
        dxu1_p50 = stats_mod.summarize(DXU1_LAT)["p50"]
        perf_p90_med = stats_mod.summarize(P90)["p50"]
        self.assertAlmostEqual(ol["p50_ms"], dxu1_p50)
        self.assertAlmostEqual(ol["p50_ms"], 16.0)
        self.assertAlmostEqual(ol["p90_ms"], perf_p90_med)
        self.assertAlmostEqual(ol["p90_ms"], 25.0)
        self.assertEqual(ol["max_ms"], 42.0)
        self.assertAlmostEqual(ol["mean_ms"], 16.8)
        self.assertIsNone(ol["p99_ms"])
        self.assertIn("P1", ol["p99_gap"])
        self.assertIn("DXU1", ol["p50_source"])
        self.assertEqual(ol["dxu1_p50"]["n"], 5)
        self.assertEqual(ol["perf_windows"]["n"], 10)
        self.assertEqual(ol["perf_windows"]["frames_in_windows"], 2400)

        # events: handshake + first_frame + decoder_hw + input_queue_full(warn)
        ev = m["events"]
        self.assertEqual(ev["total"], 4)
        self.assertEqual(ev["invalid_count"], 0)
        self.assertEqual(ev["invalid_counts"], {})
        self.assertEqual(ev["warning_count"], 1)
        self.assertEqual(ev["warning_counts"], {"input_queue_full": 1})
        self.assertEqual(ev["hard_event_count"], 0)
        self.assertTrue(ev["first_frame_seen"])
        self.assertEqual(ev["handshake"]["kind"], "handshake")
        self.assertEqual(ev["handshake"]["width"], 2560)
        self.assertEqual(ev["handshake"]["fps"], 120)

        # native windows
        np_ = m["native_perf"]
        self.assertEqual(np_["window_count"], 4)
        self.assertAlmostEqual(np_["fps"]["mean"], 118.0)
        self.assertAlmostEqual(np_["mbps"]["mean"], 39.5)
        self.assertAlmostEqual(np_["enc_p50_ms"]["p50"], 2.0)
        self.assertAlmostEqual(np_["enc_p90_ms"]["p50"], 5.0)
        self.assertEqual(np_["dropped_delta"], 0)
        self.assertEqual(np_["dropped_last"], 0)
        self.assertIsNone(np_["repeats_max"] and None or None)
        self.assertEqual(np_["repeats_max"], 0)

    def test_headline_metrics_flattening(self):
        h = stats_mod.headline_metrics(build_synthetic_metrics())
        self.assertEqual(h["old_latency_p50_ms"], 16.0)
        self.assertEqual(h["old_latency_p90_ms"], 25.0)
        self.assertIsNone(h["old_latency_p99_ms"])
        self.assertEqual(h["old_latency_max_ms"], 42.0)
        self.assertAlmostEqual(h["old_latency_p50_dxu1_mean_ms"], 16.8)
        self.assertEqual(h["old_latency_p50_reports"], 5)
        self.assertAlmostEqual(h["capture_fps_mean"], 119.7)
        self.assertEqual(h["capture_fps_min"], 118.0)
        self.assertEqual(h["capture_fps_n"], 10)
        self.assertAlmostEqual(h["host_fps_mean"], 120.0)
        self.assertAlmostEqual(h["host_mbps_mean"], 40.0)
        self.assertAlmostEqual(h["client_recv_fps_mean"], 119.6)
        self.assertEqual(h["client_recv_fps_min"], 119.0)
        self.assertAlmostEqual(h["client_shown_fps_mean"], 119.2)
        self.assertEqual(h["client_shown_fps_min"], 118.0)
        self.assertAlmostEqual(h["client_mbps_mean"], 41.0)
        self.assertEqual(h["client_reports"], 5)
        self.assertEqual(h["net_ms_median"], 3.0)
        self.assertEqual(h["iq_ms_median"], 1.0)
        self.assertEqual(h["dec_ms_median"], 5.0)
        self.assertEqual(h["codec_ms_median"], 2.0)
        self.assertEqual(h["phone_perf_windows"], 10)
        self.assertEqual(h["dropped_out"], 0)
        self.assertEqual(h["skipped_delta"], 0)
        self.assertEqual(h["hard_events"], 0)
        self.assertEqual(h["events_total"], 4)
        self.assertAlmostEqual(h["native_fps_mean"], 118.0)
        self.assertAlmostEqual(h["native_mbps_mean"], 39.5)
        self.assertEqual(h["native_enc_p50_ms_median"], 2.0)
        self.assertEqual(h["native_enc_p90_ms_median"], 5.0)
        self.assertEqual(h["native_repeats_max"], 0)
        self.assertEqual(h["native_dropped"], 0)
        self.assertEqual(h["native_windows"], 4)
        self.assertIsNone(h["fresh_ratio"])
        self.assertIsNone(h["true_present_p50_ms"])
        # every AA metric must exist in the flattened headline
        for key in stats_mod.AA_DEFAULT_METRICS:
            self.assertIn(key, h)

    def test_dxu1_only_sample_is_merged_and_capture_samples_unchanged(self):
        m = build_synthetic_metrics(dxu1_only=True)
        # 10 window samples + 1 dxu1_only report sample
        self.assertEqual(m["samples"]["count"], 11)
        self.assertEqual(m["client"]["report_count"], 5)
        self.assertAlmostEqual(m["client"]["recv_fps"]["mean"], 119.6)
        # capture fps still uses the 10 window samples only
        self.assertEqual(m["capture"]["fps"]["n"], 10)
        self.assertAlmostEqual(m["capture"]["fps"]["mean"], 119.7)
        self.assertAlmostEqual(m["old_latency"]["p50_ms"], 16.0)
        self.assertEqual(m["old_latency"]["p50_source"],
                         "median of unique 2 s DXU1 latency_p50 reports (run-level median)")

    def test_invalid_and_warning_events(self):
        extra = [
            "behind (backlog 3 frames), asking the host for a keyframe",
            "clock fix: frames arrived 120.0 ms late",
            "clock fix (early): frames arrived 3.0 ms late",
            "clock resync: the two clocks drifted 5.0 ms",
            "no surface yet, dropping frames",
            "first access unit has no SPS/PPS yet, asking for a keyframe",
            "decoder configure FAILED for 2560x1600",
        ]
        m = build_synthetic_metrics(extra_events=extra)
        ev = m["events"]
        # clock_resync is a SOFT baseline event, not an invalid event.
        self.assertEqual(ev["invalid_count"], 6)
        self.assertEqual(ev["invalid_counts"], {
            "behind": 1, "clock_fix": 1, "clock_fix_early": 1,
            "decoder_configure_failed": 1, "no_sps_pps": 1, "no_surface": 1,
        })
        self.assertNotIn("clock_resync", ev["invalid_counts"])
        self.assertEqual(ev["hard_event_count"], 3)
        self.assertEqual(ev["soft_event_count"], 1)
        self.assertEqual(ev["soft_counts"], {"clock_resync": 1})
        self.assertEqual(ev["counts"]["clock_resync"], 1)
        self.assertEqual(ev["total"], 11)
        self.assertEqual(ev["warning_count"], 1)
        self.assertEqual(ev["warning_counts"], {"input_queue_full": 1})
        self.assertTrue(ev["first_frame_seen"])

    def test_dropped_counters(self):
        m = build_synthetic_metrics(
            dropped_out=[0, 0, 1, 2, 2, 2, 2, 2, 2, 2],
            skipped=[0, 0, 0, 1, 1, 1, 1, 1, 1, 1],
            dropping_index=3,
            native_drop=[0, 0, 1, 1],
        )
        pp = m["phone_perf"]
        self.assertEqual(pp["dropped_out_delta"], 2)
        self.assertEqual(pp["dropped_out_last"], 2)
        self.assertEqual(pp["skipped_delta"], 1)
        self.assertEqual(pp["dropped_windows"], 1)
        self.assertEqual(pp["frames_in_windows"], 2400)
        self.assertAlmostEqual(pp["drop_rate"], 2 / 2400.0)
        self.assertAlmostEqual(pp["dropped_windows_ratio"], 0.1)
        self.assertIn("frames_in_windows", pp["drop_rate_denominator"])
        self.assertEqual(m["native_perf"]["dropped_delta"], 1)
        self.assertEqual(m["native_perf"]["dropped_last"], 1)
        self.assertEqual(m["native_perf"]["dropped_max"], 1)
        h = stats_mod.headline_metrics(m)
        self.assertEqual(h["dropped_out"], 2)
        self.assertAlmostEqual(h["dropped_out_rate"], 2 / 2400.0)
        self.assertEqual(h["dropped_windows"], 1)
        self.assertEqual(h["soft_events"], 0)
        self.assertEqual(h["hard_events"], 0)
        self.assertEqual(h["invalid_events"], 0)
        self.assertEqual(h["skipped_delta"], 1)
        self.assertEqual(h["native_dropped"], 1)


class TestSampleTick(unittest.TestCase):
    def test_waits_until_grid_point(self):
        self.assertEqual(run_p0.sample_tick(100.0, 102.0, 101.0, 2.0, 20.0),
                         (None, 102.0))

    def test_takes_grid_point(self):
        elapsed, nxt = run_p0.sample_tick(100.0, 102.0, 102.01, 2.0, 20.0)
        self.assertAlmostEqual(elapsed, 2.0)
        self.assertEqual(nxt, 104.0)

    def test_tolerates_slightly_early_wakeup(self):
        elapsed, nxt = run_p0.sample_tick(100.0, 102.0, 101.985, 2.0, 20.0)
        self.assertAlmostEqual(elapsed, 2.0)
        self.assertEqual(nxt, 104.0)

    def test_delayed_loop_skips_missed_grid_points(self):
        elapsed, nxt = run_p0.sample_tick(100.0, 102.0, 108.04, 2.0, 20.0)
        self.assertAlmostEqual(elapsed, 8.04)
        self.assertEqual(nxt, 110.0)

    def test_miss_exactly_one_period_takes_single_real_sample(self):
        elapsed, nxt = run_p0.sample_tick(100.0, 102.0, 104.0, 2.0, 20.0)
        self.assertAlmostEqual(elapsed, 4.0)
        self.assertEqual(nxt, 106.0)

    def test_elapsed_is_clamped_to_duration(self):
        elapsed, nxt = run_p0.sample_tick(100.0, 120.0, 125.0, 2.0, 20.0)
        self.assertEqual(elapsed, 20.0)
        self.assertEqual(nxt, 126.0)

    def test_shifted_start_has_no_burst_or_zero_sample(self):
        # Regression for the 120 fps dynamic R1 run: the boundary wait timed
        # out 8 s after warmup_end and the old loop back-dated measure_start,
        # then fired four catch-up samples within 0.2 s (the first one had
        # capture_fps=0.0). After the fallback shift the grid starts at the
        # baseline time, so sampling is a clean 2 s cadence.
        measure_start = 100.0
        next_t = measure_start + 2.0
        times = [100.5, 101.5, 102.01, 104.02, 106.02, 108.03, 110.02,
                 112.01, 114.02, 116.02, 118.03, 120.0]
        samples = []
        for now in times:
            elapsed, next_t = run_p0.sample_tick(measure_start, next_t, now, 2.0, 20.0)
            if elapsed is not None:
                samples.append(elapsed)
        self.assertEqual(len(samples), 10)
        self.assertEqual(samples[0], 2.0)
        self.assertEqual(samples[-1], 20.0)
        for a, b in zip(samples, samples[1:]):
            self.assertGreaterEqual(b - a, 1.95)

    def test_stalled_poll_produces_single_real_sample_not_burst(self):
        measure_start = 100.0
        next_t = 102.0
        times = [102.01, 108.04, 110.02, 112.02, 114.02]
        samples = []
        for now in times:
            elapsed, next_t = run_p0.sample_tick(measure_start, next_t, now, 2.0, 20.0)
            if elapsed is not None:
                samples.append(elapsed)
        self.assertEqual(len(samples), 5)
        self.assertEqual(samples[0], 2.0)
        self.assertAlmostEqual(samples[1], 8.04)  # 4.0 s and 6.0 s grid points skipped
        self.assertEqual(samples[2], 10.0)
        self.assertEqual(samples[3], 12.0)
        self.assertEqual(samples[4], 14.0)


class TestValidityRules(unittest.TestCase):
    def setUp(self):
        self.clean = build_synthetic_metrics()

    def test_clean_round_has_no_reasons(self):
        self.assertEqual((run_p0.DEFAULT_MIN_PHONE_WINDOWS,
                          run_p0.DEFAULT_MIN_SAMPLES,
                          run_p0.DEFAULT_MIN_DXU1_REPORTS), (2, 5, 5))
        self.assertEqual((run_p0.DROP_FRAMES_MAX, run_p0.DROP_RATE_MAX), (60, 0.02))
        reasons = run_p0.evaluate_round_validity(
            self.clean, {}, {"ok": True}, {"ok": True})
        self.assertEqual(reasons, [])
        # explicit defaults are equivalent
        reasons = run_p0.evaluate_round_validity(
            self.clean, {}, {"ok": True}, {"ok": True},
            min_phone_windows=2, min_samples=5, min_dxu1_reports=5)
        self.assertEqual(reasons, [])

    def test_error_and_incomplete(self):
        r = run_p0.evaluate_round_validity(
            None, {}, None, None, error="scene_not_visible: x", measure_done=False)
        self.assertEqual(r, ["round_failed"])
        r2 = run_p0.evaluate_round_validity(
            None, {}, None, None, error=None, measure_done=False)
        self.assertEqual(r2, ["measurement_incomplete"])

    def test_clock_resync_alone_is_valid(self):
        m = build_synthetic_metrics(extra_events=[
            "clock resync: the two clocks drifted 5.0 ms",
            "clock resync: the two clocks drifted -3.0 ms",
        ])
        ev = m["events"]
        self.assertEqual(ev["soft_event_count"], 2)
        self.assertEqual(ev["soft_counts"], {"clock_resync": 2})
        self.assertEqual(ev["hard_event_count"], 0)
        self.assertEqual(ev["invalid_count"], 0)
        self.assertEqual(ev["invalid_counts"], {})
        self.assertEqual(ev["counts"]["clock_resync"], 2)
        self.assertEqual(run_p0.evaluate_round_validity(
            m, {}, {"ok": True}, {"ok": True}), [])
        bt = run_p0.baseline_tolerated_for_metrics(m)
        self.assertEqual(bt["clock_resync"], 2)
        self.assertFalse(bt["gross"])

    def test_invalid_event_reasons(self):
        m = build_synthetic_metrics(extra_events=[
            "behind (backlog 3 frames), asking the host for a keyframe",
            "clock fix: frames arrived 120.0 ms late",
            "clock fix (early): frames arrived 3.0 ms late",
            "decoder configure FAILED for 2560x1600",
            "no surface yet, dropping frames",
            "first access unit has no SPS/PPS yet, asking for a keyframe",
        ])
        reasons = run_p0.evaluate_round_validity(m, {}, {"ok": True}, {"ok": True})
        for kind in ("behind", "clock_fix", "clock_fix_early",
                     "decoder_configure_failed", "no_surface", "no_sps_pps"):
            self.assertIn("event:%s=1" % kind, reasons)
        self.assertFalse(any(r.startswith("event:clock_resync") for r in reasons))

    def test_dropped_out_within_threshold_is_valid(self):
        m = build_synthetic_metrics(
            dropped_out=[0, 0, 1, 2, 2, 2, 2, 2, 2, 2], dropping_index=3)
        bt = run_p0.baseline_tolerated_for_metrics(m)
        self.assertEqual(bt["dropped_out_delta"], 2)
        self.assertEqual(bt["dropped_windows"], 1)
        self.assertEqual(bt["frames_in_windows"], 2400)
        self.assertAlmostEqual(bt["drop_rate"], 2 / 2400.0)
        self.assertAlmostEqual(bt["dropped_windows_ratio"], 0.1)
        self.assertFalse(bt["gross"])
        self.assertEqual(run_p0.evaluate_round_validity(
            m, {}, {"ok": True}, {"ok": True}), [])
        # boundary: 48/2400 = 2.00% and 48 <= 60 frames is tolerated
        m_edge = build_synthetic_metrics(dropped_out=[0] + [48] * 9)
        bt_edge = run_p0.baseline_tolerated_for_metrics(m_edge)
        self.assertEqual(bt_edge["dropped_out_delta"], 48)
        self.assertAlmostEqual(bt_edge["drop_rate"], 0.02)
        self.assertFalse(bt_edge["gross"])
        self.assertEqual(run_p0.evaluate_round_validity(
            m_edge, {}, {"ok": True}, {"ok": True}), [])
        # dropped_windows is informational only: 9/10 windows had a drop,
        # but the delta (9) and rate (0.375%) stay far below the limits
        m_many = build_synthetic_metrics(
            dropped_out=list(range(10)),
            dropping_indices=[1, 2, 3, 4, 5, 6, 7, 8, 9])
        bt_many = run_p0.baseline_tolerated_for_metrics(m_many)
        self.assertEqual(bt_many["dropped_out_delta"], 9)
        self.assertEqual(bt_many["dropped_windows"], 9)
        self.assertAlmostEqual(bt_many["dropped_windows_ratio"], 0.9)
        self.assertFalse(bt_many["gross"])
        self.assertEqual(run_p0.evaluate_round_validity(
            m_many, {}, {"ok": True}, {"ok": True}), [])

    def test_dropped_out_gross_frames_threshold(self):
        # delta=61 > 60 frames, but 61/40000 = 0.15% is below the 2% rate cap
        m = build_synthetic_metrics(
            dropped_out=[0] + [61] * 9, samples_per_window=4000)
        bt = run_p0.baseline_tolerated_for_metrics(m)
        self.assertEqual(bt["dropped_out_delta"], 61)
        self.assertEqual(bt["frames_in_windows"], 40000)
        self.assertAlmostEqual(bt["drop_rate"], 61 / 40000.0)
        self.assertTrue(bt["gross"])
        reasons = run_p0.evaluate_round_validity(m, {}, {"ok": True}, {"ok": True})
        self.assertEqual(len(reasons), 1)
        self.assertTrue(reasons[0].startswith("phone_dropped_out_gross=delta=61,"),
                        reasons)
        self.assertIn("max_frames=60", reasons[0])
        self.assertIn("max_rate=0.02", reasons[0])

    def test_dropped_out_gross_rate_threshold(self):
        # delta=49 <= 60 frames, but 49/2400 = 2.04% > 2%
        m = build_synthetic_metrics(dropped_out=[0] + [49] * 9)
        bt = run_p0.baseline_tolerated_for_metrics(m)
        self.assertEqual(bt["dropped_out_delta"], 49)
        self.assertAlmostEqual(bt["drop_rate"], 49 / 2400.0)
        self.assertTrue(bt["gross"])
        reasons = run_p0.evaluate_round_validity(m, {}, {"ok": True}, {"ok": True})
        self.assertEqual(len(reasons), 1)
        self.assertTrue(reasons[0].startswith("phone_dropped_out_gross=delta=49,"),
                        reasons)
        self.assertIn("frames=2400", reasons[0])
        # custom thresholds are honoured
        self.assertEqual(run_p0.evaluate_round_validity(
            m, {}, {"ok": True}, {"ok": True},
            max_drop_frames=100, max_drop_rate=0.05), [])
        # no frames_in_windows denominator -> only the 60-frame cap applies
        no_frames = {"phone_perf": {"dropped_out_delta": 70, "window_count": 10},
                     "capture": {"fps": {"n": 10}}, "client": {"report_count": 5},
                     "native_perf": {"window_count": 4, "dropped_delta": 0},
                     "events": {}}
        r_nf = run_p0.evaluate_round_validity(
            no_frames, {}, {"ok": True}, {"ok": True})
        self.assertEqual(r_nf, ["phone_dropped_out_gross=delta=70,drop_rate=na,frames=na,max_frames=60,max_rate=0.02"])
        no_frames["phone_perf"]["dropped_out_delta"] = 60
        self.assertEqual(run_p0.evaluate_round_validity(
            no_frames, {}, {"ok": True}, {"ok": True}), [])

    def test_phone_window_threshold_two_valid_one_invalid(self):
        samples, phone, native, events = build_synthetic_round()
        two = stats_mod.build_run_metrics(
            samples, phone_perf=phone[:2], native_perf=native, events=events)
        self.assertEqual(two["phone_perf"]["window_count"], 2)
        self.assertEqual(two["phone_perf"]["frames_in_windows"], 480)
        self.assertEqual(run_p0.evaluate_round_validity(
            two, {}, {"ok": True}, {"ok": True}), [])
        one = stats_mod.build_run_metrics(
            samples, phone_perf=phone[:1], native_perf=native, events=events)
        self.assertEqual(one["phone_perf"]["window_count"], 1)
        reasons = run_p0.evaluate_round_validity(
            one, {}, {"ok": True}, {"ok": True})
        self.assertEqual(reasons, ["insufficient_phone_perf_windows=1<2"])
        self.assertEqual(run_p0.evaluate_round_validity(
            one, {}, {"ok": True}, {"ok": True}, min_phone_windows=1), [])

    def test_dxu1_report_threshold(self):
        m = build_synthetic_metrics(dxu1_embed={0: 0, 1: 1, 2: 2, 3: 3})
        self.assertEqual(m["client"]["report_count"], 4)
        reasons = run_p0.evaluate_round_validity(
            m, {}, {"ok": True}, {"ok": True})
        self.assertEqual(reasons, ["insufficient_dxu1_reports=4<5"])
        self.assertEqual(run_p0.evaluate_round_validity(
            m, {}, {"ok": True}, {"ok": True}, min_dxu1_reports=4), [])
        # capture samples and DXU1 reports have independent thresholds
        m_cap = build_synthetic_metrics()
        reasons_cap = run_p0.evaluate_round_validity(
            m_cap, {}, {"ok": True}, {"ok": True},
            min_samples=11, min_dxu1_reports=5)
        self.assertEqual(reasons_cap, ["insufficient_capture_samples=10<11"])

    def test_skipped_native_and_insufficient_reasons(self):
        m = build_synthetic_metrics(
            dropped_out=[0, 0, 1, 2, 2, 2, 2, 2, 2, 2],
            skipped=[0, 0, 0, 1, 1, 1, 1, 1, 1, 1],
            dropping_index=3,
            native_drop=[0, 0, 1, 1],
        )
        reasons = run_p0.evaluate_round_validity(m, {}, {"ok": True}, {"ok": True})
        # dropped_out (delta=2) and dropped_windows are tolerated now;
        # skipped and native drops remain hard failures
        self.assertFalse(any(r.startswith("phone_dropped_out") for r in reasons), reasons)
        self.assertFalse(any(r.startswith("phone_dropped_windows") for r in reasons), reasons)
        self.assertIn("phone_skipped_delta=1", reasons)
        self.assertIn("native_dropped_delta=1", reasons)
        # thresholds above what the round provides
        strict = run_p0.evaluate_round_validity(
            self.clean, {}, {"ok": True}, {"ok": True},
            min_phone_windows=11, min_samples=11, min_dxu1_reports=6)
        self.assertIn("insufficient_phone_perf_windows=10<11", strict)
        self.assertIn("insufficient_capture_samples=10<11", strict)
        self.assertIn("insufficient_dxu1_reports=5<6", strict)

    def test_native_single_window_drop(self):
        m = build_synthetic_metrics(native_drop=[0, 3, 3, 3])
        # dropped count starts at 3 and stays -> delta 0, but the last window
        # still reports dropped_last=3; window_count is 4 so not single-window.
        reasons = run_p0.evaluate_round_validity(m, {}, {"ok": True}, {"ok": True})
        self.assertNotIn("native_dropped_single_window=3", reasons)
        # Rebuild with a single native window to trigger the rule.
        samples, phone, native, events = build_synthetic_round(native_drop=[2, 2, 2, 2])
        m_one = stats_mod.build_run_metrics(samples, phone_perf=phone,
                                            native_perf=native[:1], events=events)
        reasons2 = run_p0.evaluate_round_validity(m_one, {}, {"ok": True}, {"ok": True})
        self.assertIn("native_dropped_single_window=2", reasons2)
        # delta itself is 0 (one window), so only the single-window rule fires
        self.assertNotIn("native_dropped_delta=2", reasons2)

    def test_anomaly_codes(self):
        anomalies = {
            "session_fatal": {"code": "session_fatal", "count": 1},
            "capture_dead": {"code": "capture_dead", "count": 2},
            "scene_exited": {"code": "scene_exited", "count": 1},
            "some_benign_note": {"code": "some_benign_note", "count": 1},
        }
        reasons = run_p0.evaluate_round_validity(
            self.clean, anomalies, {"ok": True}, {"ok": True})
        self.assertIn("anomaly:session_fatal", reasons)
        self.assertIn("anomaly:capture_dead", reasons)
        self.assertIn("anomaly:scene_exited", reasons)
        self.assertNotIn("anomaly:some_benign_note", reasons)
        # list form also accepted
        reasons2 = run_p0.evaluate_round_validity(
            self.clean, [{"code": "client_down"}, "server_gone", "looks_fine"],
            {"ok": True}, {"ok": True})
        self.assertIn("anomaly:client_down", reasons2)
        self.assertIn("anomaly:server_gone", reasons2)
        self.assertNotIn("anomaly:looks_fine", reasons2)

    def test_scene_not_visible_reasons(self):
        reasons = run_p0.evaluate_round_validity(
            self.clean, {}, {"ok": False}, {"ok": False})
        self.assertIn("scene_not_visible_at_start", reasons)
        self.assertIn("scene_not_visible_at_end", reasons)
        reasons2 = run_p0.evaluate_round_validity(
            self.clean, {}, None, {"ok": True})
        self.assertEqual(reasons2, [])


class TestValidRoundFilteringAndAggregation(unittest.TestCase):
    def test_filter_valid_rounds(self):
        rounds = [
            make_round(1, True),
            make_round(2, False, error="capture_dead: x"),
            make_round(3, True, invalid=True),   # defensive: ok but invalid
            make_round(4, True),
        ]
        valid = run_p0.filter_valid_rounds(rounds)
        self.assertEqual([r["round"] for r in valid], [1, 4])
        self.assertEqual(run_p0.filter_valid_rounds([]), [])
        self.assertEqual(run_p0.filter_valid_rounds(None), [])

    def test_aggregate_uses_valid_rounds_only(self):
        rounds = build_summary_rounds()
        agg = run_p0.aggregate_valid_rounds(rounds)
        self.assertEqual(agg["valid_rounds"], 4)
        self.assertEqual(agg["source"], "valid rounds only (ok and not invalid)")
        m = agg["metrics"]
        # invalid round 3 (p50=9999, fps=1.0) must not leak into any statistic
        p50 = m["old_latency_p50_ms"]
        self.assertEqual(p50["n"], 4)
        self.assertEqual(p50["n_valid_rounds_with_value"], 4)
        self.assertEqual(p50["n_total_rounds"], 5)
        self.assertNotIn(9999.0, [p50["min"], p50["max"], p50["mean"]])
        self.assertEqual(p50["min"], 16.0)
        self.assertEqual(p50["max"], 19.0)
        self.assertAlmostEqual(p50["mean"], 17.5)
        # app p50: sorted[floor(3*0.5+0.5)=2] -> 18; nearest-rank p50 -> 17
        self.assertEqual(p50["p50"], 18.0)
        self.assertEqual(p50["p50_nr"], 17.0)
        self.assertEqual(p50["p90"], 19.0)
        self.assertEqual(p50["p99"], 19.0)
        self.assertEqual(p50["p99_nr"], 19.0)
        self.assertEqual(m["capture_fps_mean"]["n"], 4)
        self.assertAlmostEqual(m["capture_fps_mean"]["min"], 119.7)
        self.assertAlmostEqual(m["capture_fps_mean"]["mean"], 119.85)
        self.assertAlmostEqual(m["host_mbps_mean"]["mean"], 40.75)
        self.assertAlmostEqual(m["client_recv_fps_mean"]["mean"], 119.75)
        self.assertAlmostEqual(m["client_shown_fps_mean"]["mean"], 119.35)
        # a metric that is always None (old_latency_p99_ms) stays n=0 / None
        p99 = m["old_latency_p99_ms"]
        self.assertEqual(p99["n"], 0)
        self.assertIsNone(p99["mean"])
        self.assertIsNone(p99["p50"])
        self.assertIsNone(p99["p90"])
        self.assertIsNone(p99["p99"])
        self.assertIsNone(p99["p99_nr"])
        self.assertEqual(p99["n_valid_rounds_with_value"], 0)
        # every headline key from the rounds appears in the aggregate
        for key in rounds[0]["headline"]:
            self.assertIn(key, m)

    def test_aggregate_without_valid_rounds(self):
        rounds = [make_round(1, False, error="unlock_failed: x")]
        agg = run_p0.aggregate_valid_rounds(rounds)
        self.assertEqual(agg["valid_rounds"], 0)
        self.assertIn("old_latency_p50_ms", agg["metrics"])
        s = agg["metrics"]["old_latency_p50_ms"]
        self.assertEqual(s["n"], 0)
        self.assertIsNone(s["mean"])
        self.assertIsNone(s["p99_nr"])

    def test_failure_reasons(self):
        rounds = [
            make_round(1, True),
            make_round(2, False, error="scene_not_visible: no hwnd",
                       reasons=["scene_not_visible_at_start", "event:behind=1"]),
            make_round(3, False, error="unlock_failed: keyguard",
                       reasons=["round_failed"]),
            make_round(4, False, error="scene_not_visible: no monitor",
                       reasons=["event:behind=1", "anomaly:capture_dead"]),
            make_round(5, True),
        ]
        fr = run_p0.failure_reasons_from_rounds(rounds)
        self.assertEqual(fr["error_codes"], {"scene_not_visible": 2, "unlock_failed": 1})
        self.assertEqual(fr["invalid_reason_codes"], {
            "scene_not_visible_at_start": 1, "event:behind": 2,
            "round_failed": 1, "anomaly:capture_dead": 1,
        })
        self.assertEqual(fr["failed_rounds"], [2, 3, 4])

    def test_failure_reasons_exclude_tolerated_baseline(self):
        rounds = [
            make_round(1, True, p50=16.0, p90=25.0, pmax=42.0, cfps=119.7,
                       recv=119.6, shown=119.2, mbps=40.0,
                       resync=3, dropped_out=11, dropped_windows=5, frames=1800),
            make_round(2, True, p50=17.0, p90=26.0, pmax=43.0, cfps=119.8,
                       recv=119.7, shown=119.3, mbps=40.5,
                       resync=7, dropped_out=18, dropped_windows=7, frames=1900),
        ]
        # Valid P0 rounds with resync/dropped_out carry no failure codes at all.
        fr = run_p0.failure_reasons_from_rounds(rounds)
        self.assertEqual(fr, {"error_codes": {}, "invalid_reason_codes": {},
                              "failed_rounds": []})
        bt = run_p0.baseline_tolerated_from_rounds(rounds)
        self.assertEqual(bt["n_rounds"], 2)
        self.assertEqual(bt["clock_resync_total"], 10)
        self.assertEqual(bt["dropped_out_total"], 29)
        self.assertEqual(bt["dropped_windows_total"], 12)
        self.assertEqual(bt["frames_in_windows_total"], 3700)
        # Gross drop + hard event keep their original reason codes.
        rounds.append(make_round(
            3, False, p50=999.0, p90=999.0, pmax=999.0, cfps=1.0,
            recv=1.0, shown=1.0, mbps=1.0, error="",
            reasons=["event:clock_fix=1",
                     "phone_dropped_out_gross=delta=61,drop_rate=0.015250,frames=4000,max_frames=60,max_rate=0.02"],
            resync=1, dropped_out=61, dropped_windows=1, frames=4000,
            gross=True))
        fr2 = run_p0.failure_reasons_from_rounds(rounds)
        self.assertEqual(fr2["error_codes"], {})
        self.assertEqual(fr2["invalid_reason_codes"], {
            "event:clock_fix": 1, "phone_dropped_out_gross": 1})
        self.assertEqual(fr2["failed_rounds"], [3])
        bt2 = run_p0.baseline_tolerated_from_rounds(rounds)
        self.assertEqual(bt2["clock_resync_total"], 11)
        self.assertEqual(bt2["clock_resync_per_round"], [3, 7, 1])
        self.assertEqual(bt2["dropped_out_total"], 90)
        self.assertEqual(bt2["dropped_out_per_round"], [11, 18, 61])
        self.assertEqual(bt2["dropped_windows_total"], 13)
        self.assertEqual(bt2["frames_in_windows_total"], 7700)
        self.assertAlmostEqual(bt2["measure_seconds_total"], 60.3)
        self.assertAlmostEqual(bt2["clock_resync_per_min"], 11.0 / (60.3 / 60.0))
        self.assertEqual([x["valid"] for x in bt2["rounds"]], [True, True, False])
        self.assertTrue(bt2["rounds"][2]["gross"])
        self.assertAlmostEqual(bt2["drop_rate_mean"],
                               (11 / 1800.0 + 18 / 1900.0 + 61 / 4000.0) / 3.0)
        self.assertEqual(bt2["drop_rate_n"], 3)


class TestAANoiseFloorFromRounds(unittest.TestCase):
    def test_noise_floor_excludes_invalid_and_applies_floors(self):
        rounds = build_summary_rounds()
        aa = run_p0.aa_noise_floor_from_rounds(rounds)
        self.assertEqual(aa["n_valid_rounds"], 4)
        self.assertTrue(aa["reliable"])
        self.assertEqual(aa["reliable_rule"], ">=3 valid rounds")
        self.assertIn("A/A", aa["source"])
        self.assertEqual(set(aa["metrics"].keys()), set(stats_mod.AA_DEFAULT_METRICS))
        m = aa["metrics"]

        p50 = m["old_latency_p50_ms"]
        self.assertEqual(p50["n_rounds"], 4)
        self.assertEqual(p50["round_values"], [16.0, 17.0, 18.0, 19.0])
        self.assertEqual(p50["mde_floor"], 1.0)      # latency floor 1.0 ms
        sd = stats_mod.summarize([16.0, 17.0, 18.0, 19.0])["sd"]
        self.assertAlmostEqual(p50["sd"], sd)
        self.assertAlmostEqual(p50["mde"], max(2.0 * sd, 1.0))
        self.assertAlmostEqual(p50["mde"], 2.0 * sd)
        self.assertIsNone(p50["waiver_note"])
        self.assertTrue(p50["reliable"])
        self.assertNotIn(9999.0, p50["round_values"])

        # latency max also has a 1.0 ms floor; 2*SD wins here
        pmax = m["old_latency_max_ms"]
        self.assertEqual(pmax["round_values"], [42.0, 43.0, 44.0, 45.0])
        self.assertEqual(pmax["mde_floor"], 1.0)
        self.assertAlmostEqual(pmax["mde"], max(2.0 * pmax["sd"], 1.0))

        # non-latency metrics use floor 0.0: MDE = 2*SD (SD=0.129099...)
        cfps = m["capture_fps_mean"]
        self.assertEqual(cfps["mde_floor"], 0.0)
        self.assertAlmostEqual(cfps["sd"], stats_mod.summarize([119.7, 119.8, 119.9, 120.0])["sd"])
        self.assertAlmostEqual(cfps["mde"], 2.0 * cfps["sd"])
        self.assertGreater(cfps["mde"], 0.0)
        mbps = m["host_mbps_mean"]
        self.assertEqual(mbps["mde_floor"], 0.0)
        self.assertEqual(mbps["round_values"], [40.0, 40.5, 41.0, 41.5])
        self.assertAlmostEqual(mbps["mde"], 2.0 * mbps["sd"])
        for key in ("client_recv_fps_mean", "client_shown_fps_mean"):
            self.assertEqual(m[key]["mde_floor"], 0.0)
            self.assertAlmostEqual(m[key]["mde"], 2.0 * m[key]["sd"])

    def test_floor_wins_for_constant_latency(self):
        rounds = [
            make_round(1, True, p50=10.0, p90=20.0, pmax=30.0, cfps=120.0, recv=120.0, shown=120.0, mbps=40.0),
            make_round(2, True, p50=10.0, p90=20.0, pmax=30.0, cfps=120.0, recv=120.0, shown=120.0, mbps=40.0),
            make_round(3, True, p50=10.0, p90=20.0, pmax=30.0, cfps=120.0, recv=120.0, shown=120.0, mbps=40.0),
        ]
        aa = run_p0.aa_noise_floor_from_rounds(rounds)
        m = aa["metrics"]
        self.assertEqual(m["old_latency_p50_ms"]["mde"], 1.0)   # SD 0 -> floor
        self.assertEqual(m["old_latency_p90_ms"]["mde"], 1.0)
        self.assertEqual(m["old_latency_max_ms"]["mde"], 1.0)
        self.assertEqual(m["capture_fps_mean"]["mde"], 0.0)      # SD 0, floor 0
        self.assertEqual(m["client_recv_fps_mean"]["mde"], 0.0)
        self.assertEqual(m["client_shown_fps_mean"]["mde"], 0.0)
        self.assertEqual(m["host_mbps_mean"]["mde"], 0.0)
        self.assertTrue(aa["reliable"])

    def test_two_valid_rounds_are_not_reliable(self):
        rounds = [
            make_round(1, True, p50=16.0, p90=25.0, pmax=42.0, cfps=119.7,
                       recv=119.6, shown=119.2, mbps=40.0),
            make_round(2, False, p50=999.0, p90=999.0, pmax=999.0, cfps=1.0,
                       recv=1.0, shown=1.0, mbps=1.0),
            make_round(3, True, p50=18.0, p90=27.0, pmax=44.0, cfps=119.9,
                       recv=119.8, shown=119.4, mbps=41.0),
        ]
        aa = run_p0.aa_noise_floor_from_rounds(rounds)
        self.assertEqual(aa["n_valid_rounds"], 2)
        self.assertFalse(aa["reliable"])
        p50 = aa["metrics"]["old_latency_p50_ms"]
        self.assertEqual(p50["n_rounds"], 2)
        self.assertEqual(p50["round_values"], [16.0, 18.0])
        self.assertFalse(p50["reliable"])
        self.assertIn("fewer than 3 valid rounds", p50["waiver_note"])

    def test_zero_valid_rounds_schema(self):
        aa = run_p0.aa_noise_floor_from_rounds([
            make_round(1, False, error="capture_dead: x")])
        self.assertEqual(aa["n_valid_rounds"], 0)
        self.assertFalse(aa["reliable"])
        for key in stats_mod.AA_DEFAULT_METRICS:
            m = aa["metrics"][key]
            self.assertEqual(m["n_rounds"], 0)
            self.assertFalse(m["reliable"])
            self.assertIsNone(m["mde"])
            self.assertIsNone(m["mean"])
            self.assertIsNone(m["p99_nr"])
        # latency entries still record their configured MDE floor
        self.assertEqual(aa["metrics"]["old_latency_p50_ms"]["mde_floor"], 1.0)
        self.assertEqual(aa["metrics"]["capture_fps_mean"]["mde_floor"], 0.0)


class TestSummarySchema(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="bench_p0_summary_test_")
        self.runner = make_runner(self.tmp)
        self.runner.rounds = build_summary_rounds()
        self.runner.env = {"repo": {"app_version": "2.4.9"}, "bench": {}}
        self.runner.rect = {"left": 0, "top": 0, "right": 2560, "bottom": 1600,
                            "width": 2560, "height": 1600, "hz": 120,
                            "primary": False}
        self.runner.rect_source = "Session.apply_display()"
        self.runner.linkspeed_before = {"mbps": 380.0, "error": None,
                                        "verdict": "good", "seconds": 6.0}
        self.runner.linkspeed_after = {"mbps": 390.0, "error": None,
                                       "verdict": "good", "seconds": 6.0}
        self.runner.warnings = ["display size adjusted by host"]
        self.runner.top_error = None

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_summary_top_level_schema(self):
        s = self.runner._build_summary("partial")
        expected_top = {
            "schema", "runner", "runner_version", "run_id", "generated_at",
            "generated_at_epoch", "status", "mode", "repo", "app_version",
            "serial", "model", "device_selection", "pinned_adb",
            "emulator_allowed", "config_sha256", "config_file", "env_file",
            "env_sha256", "rounds_planned", "rounds_done", "valid_rounds",
            "invalid_rounds", "duration_s", "warmup_s", "warmup_effective_s",
            "sample_interval_s", "min_phone_windows", "min_samples",
            "min_dxu1_reports", "validity_rules", "baseline_tolerated", "scene",
            "display", "top_error", "warnings", "linkspeed", "failure_reasons",
            "rounds", "aggregate", "aa_noise_floor", "gaps", "artifacts",
        }
        self.assertEqual(set(s.keys()), expected_top)
        self.assertEqual(s["schema"], "droidextend.bench.p0.summary/1")
        self.assertEqual(s["runner"], "tools/bench/run_p0.py")
        self.assertEqual(s["runner_version"], run_p0.RUNNER_VERSION)
        self.assertEqual(s["status"], "partial")
        self.assertEqual(s["mode"], "static")
        self.assertEqual(s["repo"], _ROOT)
        self.assertEqual(s["app_version"], "2.4.9")
        self.assertEqual(s["serial"], "d1de99c4")
        self.assertEqual(s["model"], "24091RPADC")
        self.assertTrue(s["pinned_adb"])
        self.assertFalse(s["emulator_allowed"])
        self.assertEqual(s["config_sha256"], self.runner.config_sha256)
        self.assertEqual(s["config_file"], "config.json")
        self.assertEqual(s["env_file"], "env.json")
        self.assertIsNone(s["env_sha256"])   # runner fills it after env finalize
        self.assertEqual(s["rounds_planned"], 5)
        self.assertEqual(s["rounds_done"], 5)
        self.assertEqual(s["valid_rounds"], 4)
        self.assertEqual(s["invalid_rounds"], 1)
        self.assertEqual(s["duration_s"], 20.0)
        self.assertEqual(s["warmup_s"], 5.0)
        self.assertEqual(s["warmup_effective_s"], 6.0)
        self.assertEqual(s["sample_interval_s"], 2.0)
        self.assertEqual(s["min_phone_windows"], 2)
        self.assertEqual(s["min_samples"], 5)
        self.assertEqual(s["min_dxu1_reports"], 5)
        self.assertIsNone(s["top_error"])
        # machine-readable round-trip
        text = json.dumps(s, ensure_ascii=False)
        self.assertEqual(json.loads(text)["schema"], s["schema"])

    def test_summary_rounds_and_aggregate(self):
        s = self.runner._build_summary("partial")
        self.assertEqual(len(s["rounds"]), 5)
        r3 = s["rounds"][2]
        self.assertEqual(r3["round"], 3)
        self.assertFalse(r3["ok"])
        self.assertTrue(r3["invalid"])
        self.assertEqual(r3["invalid_reasons"], ["event:behind=1", "anomaly:capture_dead"])
        self.assertEqual(r3["error"], "scene_not_visible: not verified")
        self.assertEqual(r3["old_latency"]["p50_ms"], 9999.0)
        self.assertIsNone(r3["old_latency"]["p99_ms"])
        self.assertEqual(r3["old_latency"]["p99_gap"],
                         "existing Android instrumentation emits only p50/p90/max; P1")
        r1 = s["rounds"][0]
        self.assertTrue(r1["ok"])
        self.assertFalse(r1["invalid"])
        self.assertEqual(r1["old_latency"]["p50_ms"], 16.0)
        self.assertTrue(r1["scene"]["verified"])
        self.assertEqual(r1["files"]["round"], "round_01/round.json")
        self.assertEqual(r1["baseline_tolerated"]["clock_resync"], 3)
        self.assertEqual(r1["baseline_tolerated"]["dropped_out_delta"], 11)
        self.assertEqual(r1["baseline_tolerated"]["dropped_windows"], 5)
        self.assertAlmostEqual(r1["baseline_tolerated"]["drop_rate"], 11 / 1800.0)
        self.assertFalse(r1["baseline_tolerated"]["gross"])
        for key in ("round", "ok", "invalid", "invalid_reasons", "error", "warnings",
                    "duration_s", "measure_span_s", "warmup_s", "warmup_effective_s",
                    "boundary_source", "backend_used", "stream_fps", "scene",
                    "handshake", "unlock", "samples", "window_samples",
                    "phone_windows", "native_windows", "dxu1_reports",
                    "events_window", "anomalies", "old_latency", "headline",
                    "baseline_tolerated", "files"):
            self.assertIn(key, r1, key)

        agg = s["aggregate"]
        self.assertEqual(agg["source"], "valid rounds only (ok and not invalid)")
        self.assertEqual(agg["valid_rounds"], 4)
        m = agg["metrics"]
        p50 = m["old_latency_p50_ms"]
        for key in ("n", "mean", "sd", "cv", "cv_pct", "min", "max", "range",
                    "p50", "p90", "p99", "p50_nr", "p90_nr", "p99_nr",
                    "n_valid_rounds_with_value", "n_total_rounds"):
            self.assertIn(key, p50, key)
        self.assertEqual(p50["n"], 4)
        self.assertEqual(p50["n_valid_rounds_with_value"], 4)
        self.assertEqual(p50["n_total_rounds"], 5)
        self.assertEqual(p50["p50"], 18.0)
        self.assertEqual(p50["p50_nr"], 17.0)
        self.assertEqual(p50["p90"], 19.0)
        self.assertEqual(p50["p99"], 19.0)
        self.assertEqual(p50["max"], 19.0)
        self.assertAlmostEqual(p50["mean"], 17.5)
        self.assertEqual(m["capture_fps_mean"]["n"], 4)
        self.assertEqual(m["old_latency_p99_ms"]["n"], 0)
        self.assertIsNone(m["old_latency_p99_ms"]["p99"])
        self.assertEqual(m["old_latency_p99_ms"]["n_total_rounds"], 5)

    def test_summary_linkspeed_aa_and_failures(self):
        s = self.runner._build_summary("partial")
        ls = s["linkspeed"]
        self.assertEqual(ls["before"]["mbps"], 380.0)
        self.assertEqual(ls["after"]["mbps"], 390.0)
        self.assertEqual(ls["min_mbps"], 380.0)
        self.assertEqual(ls["max_mbps"], 390.0)
        self.assertEqual(ls["mean_mbps"], 385.0)
        self.assertIn("MiB", ls["unit_note"])

        aa = s["aa_noise_floor"]
        self.assertEqual(aa["n_valid_rounds"], 4)
        self.assertTrue(aa["reliable"])
        self.assertEqual(set(aa["metrics"].keys()), set(stats_mod.AA_DEFAULT_METRICS))
        p50 = aa["metrics"]["old_latency_p50_ms"]
        self.assertEqual(p50["n_rounds"], 4)
        self.assertEqual(p50["round_values"], [16.0, 17.0, 18.0, 19.0])
        self.assertEqual(p50["mde_floor"], 1.0)
        self.assertAlmostEqual(p50["mde"], 2.0 * stats_mod.summarize([16.0, 17.0, 18.0, 19.0])["sd"])
        self.assertTrue(p50["reliable"])
        self.assertIsNone(p50["waiver_note"])
        self.assertNotIn(9999.0, p50["round_values"])
        cfps = aa["metrics"]["capture_fps_mean"]
        self.assertEqual(cfps["mde_floor"], 0.0)
        self.assertAlmostEqual(cfps["mde"], 2.0 * cfps["sd"])
        self.assertEqual(cfps["round_values"], [119.7, 119.8, 119.9, 120.0])
        note = s["aa_noise_floor"]["note"]
        self.assertIn("not a separate A/A replay run", note)
        self.assertIn("between-round dispersion", note)

        fr = s["failure_reasons"]
        self.assertEqual(fr["error_codes"], {"scene_not_visible": 1})
        self.assertEqual(fr["invalid_reason_codes"], {
            "event:behind": 1, "anomaly:capture_dead": 1})
        self.assertEqual(fr["failed_rounds"], [3])

    def test_summary_validity_rules_and_baseline_aggregate(self):
        s = self.runner._build_summary("partial")
        vr = s["validity_rules"]
        self.assertEqual(vr["schema"], "droidextend.bench.p0.validity_rules/1")
        self.assertEqual(vr["hard_events"],
                         ["behind", "clock_fix", "clock_fix_early"])
        self.assertEqual(vr["soft_events"], ["clock_resync"])
        self.assertEqual(vr["invalid_events"], [
            "behind", "clock_fix", "clock_fix_early", "decoder_configure_failed",
            "no_sps_pps", "no_surface"])
        self.assertEqual(vr["warn_events"], ["input_queue_full"])
        self.assertNotIn("clock_resync", vr["invalid_events"])
        dp = vr["drop_policy"]
        self.assertEqual(dp["max_drop_frames"], 60)
        self.assertEqual(dp["max_drop_rate"], 0.02)
        self.assertIn("frames_in_windows", dp["drop_rate_denominator"])
        self.assertIn("never invalidates", dp["dropped_windows_rule"])
        self.assertIn("phone_skipped_delta > 0", dp["still_invalid"])
        st = vr["sample_thresholds"]
        self.assertEqual((st["min_phone_windows"], st["min_samples"],
                          st["min_dxu1_reports"]), (2, 5, 5))
        self.assertIn("0.5%", vr["baseline_vs_acceptance"])
        self.assertIn("resync/clock_fix", vr["baseline_vs_acceptance"])

        # baseline_tolerated aggregate covers ALL completed rounds (valid + invalid)
        bt = s["baseline_tolerated"]
        self.assertEqual(bt["n_rounds"], 5)
        self.assertEqual(
            bt["source"],
            "all completed rounds (valid and invalid); P0 baseline tolerated "
            "clock_resync and low-rate dropped_out")
        self.assertEqual(bt["clock_resync_total"], 25)
        self.assertEqual(bt["clock_resync_per_round"], [3, 7, 6, 4, 5])
        self.assertAlmostEqual(bt["measure_seconds_total"], 100.5)
        self.assertAlmostEqual(bt["clock_resync_per_min"], 25.0 / (100.5 / 60.0))
        self.assertEqual(bt["dropped_out_total"], 550)
        self.assertEqual(bt["dropped_out_per_round"], [11, 18, 500, 10, 11])
        self.assertEqual(bt["dropped_windows_total"], 33)
        self.assertEqual(bt["dropped_windows_per_round"], [5, 7, 10, 6, 5])
        self.assertEqual(bt["frames_in_windows_total"], 8500)
        expected_rates = [11 / 1800.0, 18 / 1900.0, 500 / 1200.0,
                          10 / 1850.0, 11 / 1750.0]
        for got, want in zip(bt["drop_rate_per_round"], expected_rates):
            self.assertAlmostEqual(got, want)
        self.assertAlmostEqual(bt["drop_rate_mean"], sum(expected_rates) / 5.0)
        self.assertEqual(bt["drop_rate_n"], 5)
        self.assertEqual(bt["max_drop_frames"], 60)
        self.assertEqual(bt["max_drop_rate"], 0.02)
        self.assertIn("frames_in_windows", bt["note"])
        self.assertEqual([x["valid"] for x in bt["rounds"]],
                         [True, True, False, True, True])
        self.assertEqual([x["gross"] for x in bt["rounds"]],
                         [False, False, True, False, False])
        self.assertEqual(bt["rounds"][0]["clock_resync"], 3)
        self.assertEqual(bt["rounds"][0]["dropped_out_delta"], 11)
        self.assertEqual(bt["rounds"][2]["dropped_out_delta"], 500)
        # normal baseline counters never leak into failure_reasons
        fr = s["failure_reasons"]
        self.assertEqual(fr["invalid_reason_codes"], {
            "event:behind": 1, "anomaly:capture_dead": 1})
        for bad in ("phone_dropped_out_delta", "phone_dropped_windows",
                    "event:clock_resync"):
            self.assertNotIn(bad, fr["invalid_reason_codes"])
        # per-round baseline_tolerated is carried into rounds[]
        self.assertTrue(s["rounds"][2]["baseline_tolerated"]["gross"])
        self.assertEqual(s["rounds"][1]["baseline_tolerated"]["clock_resync"], 7)

    def test_summary_display_scene_and_artifacts(self):
        s = self.runner._build_summary("partial")
        d = s["display"]
        self.assertEqual(d["requested"], {
            "width": 2560, "height": 1600, "hz": 120, "fps": 120,
            "mode": "extend", "position": "right"})
        self.assertEqual(d["rect"]["width"], 2560)
        self.assertEqual(d["source"], "Session.apply_display()")
        self.assertEqual(d["warnings"], ["display size adjusted by host"])
        sc = s["scene"]
        self.assertEqual(sc["mode"], "static")
        self.assertFalse(sc["anim"])
        self.assertEqual(sc["seed"], 185)
        self.assertEqual(sc["tolerance"], 48.0)
        self.assertTrue(sc["require_monitor_exact"])
        self.assertEqual(sc["pattern"], "tools/bench/scene.py")
        for key in ("old_latency_p99_ms", "fresh_ratio", "true_present_p50_ms",
                    "fps_native_per_window"):
            self.assertIn(key, s["gaps"])
            self.assertTrue(s["gaps"][key])
        for key in ("env", "config", "run_log", "scene_ready", "scene_log",
                    "summary", "rounds"):
            self.assertIn(key, s["artifacts"])
        self.assertEqual(s["artifacts"]["summary"], "summary.json")

    def test_summary_all_valid_and_empty(self):
        self.runner.rounds = [r for r in build_summary_rounds() if r["ok"]]
        s = self.runner._build_summary("completed")
        self.assertEqual(s["status"], "completed")
        self.assertEqual(s["valid_rounds"], 4)
        self.assertEqual(s["invalid_rounds"], 0)
        self.assertEqual(s["failure_reasons"], {
            "error_codes": {}, "invalid_reason_codes": {}, "failed_rounds": []})
        self.assertEqual(s["aggregate"]["metrics"]["old_latency_p50_ms"]["n"], 4)

        # No rounds at all: schema stays complete, aggregates are empty/null.
        self.runner.rounds = []
        self.runner.linkspeed_before = None
        self.runner.linkspeed_after = None
        empty = self.runner._build_summary("failed")
        self.assertEqual(empty["rounds"], [])
        self.assertEqual(empty["valid_rounds"], 0)
        self.assertEqual(empty["aggregate"]["metrics"], {})
        self.assertEqual(empty["aggregate"]["valid_rounds"], 0)
        self.assertFalse(empty["aa_noise_floor"]["reliable"])
        self.assertEqual(empty["aa_noise_floor"]["n_valid_rounds"], 0)
        for key in stats_mod.AA_DEFAULT_METRICS:
            self.assertEqual(empty["aa_noise_floor"]["metrics"][key]["n_rounds"], 0)
        self.assertEqual(empty["linkspeed"], {"before": None, "after": None})
        # validity policy is present even when no round ran; aggregates are empty
        self.assertEqual(empty["validity_rules"]["drop_policy"]["max_drop_frames"], 60)
        self.assertEqual(empty["baseline_tolerated"]["n_rounds"], 0)
        self.assertEqual(empty["baseline_tolerated"]["clock_resync_total"], 0)
        self.assertIsNone(empty["baseline_tolerated"]["clock_resync_per_min"])
        self.assertIsNone(empty["baseline_tolerated"]["drop_rate_mean"])
        self.assertIsNone(empty["baseline_tolerated"]["frames_in_windows_total"])
        json.dumps(empty)

    def test_summary_linkspeed_skipped(self):
        self.runner.linkspeed_before = {"skipped": True, "error": "skipped by --skip-link"}
        self.runner.linkspeed_after = {"skipped": True, "error": "skipped by --skip-link"}
        s = self.runner._build_summary("completed")
        self.assertTrue(s["linkspeed"]["skipped"])
        self.assertNotIn("mean_mbps", s["linkspeed"])


class TestRunnerConfigAndGuards(unittest.TestCase):
    def test_fixed_main_config(self):
        c = run_p0.MAIN_SESSION_CONFIG
        self.assertEqual(c["mode"], "extend")
        self.assertEqual(c["position"], "right")
        self.assertEqual((c["width"], c["height"], c["hz"], c["fps"]),
                         (2560, 1600, 120, 120))
        self.assertEqual(c["encoder"], "h264_nvenc")
        self.assertEqual(c["rate_control"], "vbr")
        self.assertEqual(c["quality"], 20)
        self.assertEqual(c["bitrate_mbps"], 40)
        self.assertEqual(c["preset"], "p1")
        self.assertEqual(c["gop"], 0)
        self.assertFalse(c["draw_mouse"])
        self.assertFalse(c["touch"])
        self.assertEqual(c["backend"], "auto")
        self.assertFalse(c["match_phone"])
        self.assertFalse(c["auto_launch"])
        cfg = run_p0.validate_session_config(dict(c))
        self.assertEqual(cfg["width"], 2560)

    def test_validate_session_config_rejects_bad_values(self):
        bad = [
            {"width": 2561}, {"height": 0}, {"width": -2},
            {"mode": "mirror"}, {"mode": "bogus"},
            {"quality": 0}, {"quality": 52},
            {"bitrate_mbps": 0}, {"bitrate_mbps": 501},
            {"rate_control": "crf"}, {"gop": -1},
            {"encoder": "vp9"}, {"preset": "p9"},
            {"backend": "unknown"}, {"position": "middle"},
            {"hz": 5}, {"fps": 0},
        ]
        for patch in bad:
            cfg = dict(run_p0.MAIN_SESSION_CONFIG)
            cfg.update(patch)
            with self.assertRaises(ValueError, msg=str(patch)):
                run_p0.validate_session_config(cfg)

    def test_cli_geometry_override_1080p60(self):
        args = run_p0.build_parser().parse_args([
            "--width", "1920", "--height", "1080", "--hz", "60", "--fps", "60"])
        cfg, extras = run_p0._build_config(args, None)
        self.assertEqual((cfg["width"], cfg["height"], cfg["hz"], cfg["fps"]),
                         (1920, 1080, 60, 60))
        self.assertEqual(cfg["encoder"], "h264_nvenc")
        self.assertEqual(cfg["bitrate_mbps"], 40)
        self.assertEqual(extras, {})
        # defaults stay 2560x1600@120@120
        args2 = run_p0.build_parser().parse_args([])
        cfg2, _ = run_p0._build_config(args2, None)
        self.assertEqual((cfg2["width"], cfg2["height"], cfg2["hz"], cfg2["fps"]),
                         (2560, 1600, 120, 120))

    def test_config_json_overlay_and_unknown_key(self):
        tmp = tempfile.mkdtemp(prefix="bench_p0_cfg_test_")
        try:
            path = os.path.join(tmp, "cfg.json")
            with open(path, "w", encoding="utf-8", newline="\n") as f:
                json.dump({
                    "bitrate_mbps": 50,
                    "quality": 24,
                    "scene": {"seed": 7, "tolerance": 30},
                    "notes": "overlay test",
                }, f)
            args = run_p0.build_parser().parse_args(["--config-json", path])
            cfg, extras = run_p0._build_config(args, path)
            self.assertEqual(cfg["bitrate_mbps"], 50)
            self.assertEqual(cfg["quality"], 24)
            self.assertEqual(cfg["preset"], "p1")
            self.assertEqual(extras["seed"], 7)
            self.assertEqual(extras["tolerance"], 30)
            # _build_config normalises notes to a list (load_config_json keeps
            # the raw JSON value; env.json takes the list).
            self.assertEqual(extras["notes"], ["overlay test"])
            # nested {"session": {...}} form also accepted
            nested = os.path.join(tmp, "nested.json")
            with open(nested, "w", encoding="utf-8", newline="\n") as f:
                json.dump({"session": {"gop": 60, "touch": True},
                           "scene": {"seed": 11}, "sample_interval_s": 2.0}, f)
            ov, ex = run_p0.load_config_json(nested)
            self.assertEqual(ov, {"gop": 60, "touch": True})
            self.assertEqual(ex, {"seed": 11, "sample_interval_s": 2.0})
            # raw notes value is preserved by load_config_json itself
            raw = os.path.join(tmp, "raw_notes.json")
            with open(raw, "w", encoding="utf-8", newline="\n") as f:
                json.dump({"notes": "overlay test"}, f)
            self.assertEqual(run_p0.load_config_json(raw)[1], {"notes": "overlay test"})
            # unknown keys are rejected instead of silently ignored
            bad = os.path.join(tmp, "bad.json")
            with open(bad, "w", encoding="utf-8", newline="\n") as f:
                json.dump({"not_a_real_key": 1}, f)
            with self.assertRaises(ValueError):
                run_p0.load_config_json(bad)
        finally:
            shutil.rmtree(tmp, ignore_errors=True)

    def test_config_hash_is_canonical_and_sensitive(self):
        a = {"width": 2560, "height": 1600, "mode": "extend"}
        b = {"mode": "extend", "height": 1600, "width": 2560}
        self.assertEqual(run_p0.compute_config_hash(a), run_p0.compute_config_hash(b))
        self.assertNotEqual(run_p0.compute_config_hash(a),
                            run_p0.compute_config_hash({"width": 1920, "height": 1600, "mode": "extend"}))
        canonical = json.dumps(a, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
        h = run_p0.sha256_text(canonical)
        self.assertEqual(run_p0.compute_config_hash(a), h)
        self.assertEqual(len(h), 64)
        # fixed main config hash is stable across runs
        cfg = run_p0.validate_session_config(dict(run_p0.MAIN_SESSION_CONFIG))
        h1 = run_p0.compute_config_hash(cfg)
        h2 = run_p0.compute_config_hash(run_p0.validate_session_config(dict(run_p0.MAIN_SESSION_CONFIG)))
        self.assertEqual(h1, h2)
        self.assertEqual(h1, "23f2a0df591485363af8b67149f304d3df64dec761c528d0c20e2c62aaa672ad")

    def test_pinned_adb_filters_devices_and_refuses_foreign_serial(self):
        class FakeAdb(object):
            exe = "adb.exe"

            def __init__(self):
                self.calls = []

            def devices(self):
                return [
                    {"serial": "d1de99c4", "model": "24091RPADC", "state": "device"},
                    {"serial": "emulator-5554", "model": "sdk_gphone64_x86_64", "state": "device"},
                ]

            def run(self, *args, **kw):
                self.calls.append((args, kw))
                return (0, "ok")

            def other(self):
                return "delegated"

        inner = FakeAdb()
        pinned = run_p0.PinnedAdb(inner, "d1de99c4")
        self.assertEqual(pinned.serial, "d1de99c4")
        self.assertEqual(pinned.exe, "adb.exe")
        self.assertEqual(pinned.other(), "delegated")
        devs = pinned.devices()
        self.assertEqual([d["serial"] for d in devs], ["d1de99c4"])
        # pinned serial allowed
        self.assertEqual(pinned.run("-s", "d1de99c4", "shell", "echo", "hi"), (0, "ok"))
        # no -s at all is allowed (PinnedAdb only guards explicit serial targets)
        self.assertEqual(pinned.run("shell", "echo", "hi"), (0, "ok"))
        # another serial, including the emulator, is refused without touching adb
        for foreign in ("emulator-5554", "other-serial"):
            before = len(inner.calls)
            with self.assertRaises(RuntimeError):
                pinned.run("-s", foreign, "shell", "echo", "hi")
            self.assertEqual(len(inner.calls), before)
        with self.assertRaises(RuntimeError):
            pinned.run("-s")
        # allowed calls really reached the inner adb
        self.assertEqual(len(inner.calls), 2)

    def test_min_threshold_defaults_and_overrides(self):
        args = run_p0.build_parser().parse_args([])
        self.assertEqual((args.min_phone_windows, args.min_samples,
                          args.min_dxu1_reports), (2, 5, 5))
        args2 = run_p0.build_parser().parse_args([
            "--min-phone-windows", "4", "--min-samples", "8",
            "--min-dxu1-reports", "6"])
        self.assertEqual((args2.min_phone_windows, args2.min_samples,
                          args2.min_dxu1_reports), (4, 8, 6))
        tmp = tempfile.mkdtemp(prefix="bench_p0_min_test_")
        try:
            runner = make_runner(tmp)
            self.assertEqual(
                (runner.min_phone_windows, runner.min_samples,
                 runner.min_dxu1_reports), (2, 5, 5))
        finally:
            shutil.rmtree(tmp, ignore_errors=True)
        for flag in ("--min-phone-windows", "--min-samples", "--min-dxu1-reports"):
            bad = run_p0.build_parser().parse_args([flag, "0"])
            with self.assertRaises(ValueError, msg=flag):
                run_p0._validate_cli_ranges(bad)
        # dry-run reports the new defaults + policy and keeps the frozen hash
        cfg = run_p0.validate_session_config(dict(run_p0.MAIN_SESSION_CONFIG))
        sha = run_p0.compute_config_hash(cfg)
        plan = run_p0.cmd_dry_run(run_p0.build_parser().parse_args([]),
                                  _ROOT, None, cfg, {}, sha)
        self.assertEqual((plan["min_phone_windows"], plan["min_samples"],
                          plan["min_dxu1_reports"]), (2, 5, 5))
        self.assertEqual(plan["validity_rules"]["soft_events"], ["clock_resync"])
        self.assertEqual(plan["config_sha256"],
                         "23f2a0df591485363af8b67149f304d3df64dec761c528d0c20e2c62aaa672ad")


if __name__ == "__main__":
    unittest.main()
