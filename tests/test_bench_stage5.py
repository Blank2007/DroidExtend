"""Synthetic-data tests for the Stage-5 bench runner / compare / report tools.

No capture process is started, no adb/phone is touched and no display setting is
changed: every number comes from synthetic records / trace lines / logcat lines
built in this file.  One CLI test reads machine facts for env (read-only).
"""
from __future__ import annotations

import copy
import io
import json
import math
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
_BENCH = os.path.join(_ROOT, "tools", "bench")
if _BENCH not in sys.path:
    sys.path.insert(0, _BENCH)

import stage5  # noqa: E402
import stage5_compare as compare_mod  # noqa: E402
import stage5_metrics as metrics_mod  # noqa: E402
import stage5_report as report_mod  # noqa: E402
import stage5_runners as runners  # noqa: E402
import stage5_trace as trace_mod  # noqa: E402
import stage5_util as util  # noqa: E402
import stats as stats_mod  # noqa: E402


# --------------------------------------------------------------- synthetic data
T0 = 1_000_000          # window anchor (us)
STEP = 8333             # 120 fps
WARMUP_S = 2.0
DURATION_S = 4.0
W0 = T0 + 2_000_000
W1 = W0 + 4_000_000


def make_records(n=840, t0=T0, step=STEP, with_native=True):
    recs = []
    for i in range(n):
        ts = t0 + i * step
        recs.append({
            "seq": i, "t_stamp_us": ts, "t_recv_us": ts, "t_boundary_us": ts,
            "bytes": 20000 + (i % 7) * 100, "key": i % 120 == 0,
            "fresh": (i % 2 == 0),
            "enc_ms": 4.0 + (i % 5) * 0.25,
            "native_t_out_us": (ts - 4_000_000 - (i % 3) * 1000) if with_native else None,
        })
    return recs


def make_native_perf():
    out = []
    for k in range(4):
        out.append({
            "t_us": W0 + 500_000 + k * 1_000_000,
            "source": "native", "fps": 119.4 + 0.1 * k, "mbps": 18.2,
            "enc_p50_ms": 4.1 + 0.1 * k, "enc_p90_ms": 5.3, "enc_max_ms": 9.8,
            "acq_gap_p50_ms": 8.3, "repeats_run": 0, "repeats_max": 2,
            "dropped": 0, "dropped_max": 0,
        })
    return out


def make_phone_perf():
    rows = []
    values = [
        (22.0, 30.0, 48.0, 119.0), (22.5, 31.0, 49.0, 119.5),
        (22.2, 30.5, 50.0, 118.8), (22.8, 31.2, 47.0, 119.2),
    ]
    for k, (p50, p90, pmax, fps) in enumerate(values):
        rows.append({
            "source": "phone", "t_recv_us": W0 + k * 1_000_000,
            "fps": fps, "mbps": 17.5, "latency_p50_ms": p50,
            "latency_p90_ms": p90, "latency_max_ms": pmax,
            "dropped_out": k, "skipped": 2 * k, "net_ms": 5.0, "dec_ms": 8.0,
            "iq_ms": 2.0, "codec_ms": 6.0, "samples": 240, "dropped_flag": False,
        })
    return rows


def make_send_events():
    out = []
    for i in range(240, 720):
        ts = T0 + i * STEP
        out.append({"kind": "send", "seq": i, "t_stamp_us": ts, "t_send_us": ts + 1500,
                    "send_us": 300, "payload_bytes": 20000, "wire_bytes": 20004, "ok": True})
    return out


def make_phone_events():
    return [
        {"kind": "handshake", "text": "handshake 2560x1600@120 skew=0us"},
        {"kind": "first_frame", "text": "first frame rendered"},
        {"kind": "clock_resync", "text": "clock resync skew=100us"},
    ]


def make_session_metrics():
    return metrics_mod.build_metrics(
        arm="rust-session", warmup_s=WARMUP_S, duration_s=DURATION_S,
        window_start_us=W0, window_end_us=W1,
        records=make_records(), native_perf=make_native_perf(),
        phone_perf=make_phone_perf(), phone_events=make_phone_events(),
        trace_events=make_send_events(),
        timing={"startup_ms": 120.0, "first_frame_ms": 200.0, "stop_ms": 50.0,
                "wall_ms": 7050.0, "duration_ms": 7000.0, "exit_code": 0},
        resources=None, phone_window_us=[W0, W1],
        dxu1=[{"recv_fps": 119, "shown_fps": 118, "kbps": 15000, "latency_ms": 22}],
        capture_meta={"fps_target": 120, "notes": []},
    )


def write_round_doc(out_dir, arm, round_index, headline, tag=""):
    """Write a minimal round.json that load_round_docs/compare/report accept."""
    rd = Path(out_dir) / ("%s-r%02d%s" % (arm, round_index, ("-" + tag) if tag else ""))
    rd.mkdir(parents=True, exist_ok=True)
    doc = {"schema": util.SCHEMA_ROUND, "arm": arm, "round_index": round_index, "tag": tag,
           "status": "ok", "valid": True, "run_dir": str(rd), "headline": headline,
           "config_hash": "x", "error": None, "warnings": []}
    util.write_json(rd / "round.json", doc)
    return doc


class TestUtil(unittest.TestCase):
    def test_parse_rect(self):
        self.assertEqual(util.parse_rect("10,20,300,400"),
                         {"left": 10, "top": 20, "width": 300, "height": 400})
        self.assertEqual(util.rect_to_arg(util.parse_rect("0,0,2560,1600")), "0,0,2560,1600")
        with self.assertRaises(ValueError):
            util.parse_rect("1,2,3")
        with self.assertRaises(ValueError):
            util.parse_rect("1,2,0,4")

    def test_parse_size(self):
        self.assertEqual(util.parse_size("2560x1600"), (2560, 1600))
        with self.assertRaises(ValueError):
            util.parse_size("2560")
        with self.assertRaises(ValueError):
            util.parse_size("0x10")

    def test_json_roundtrip_and_hash(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = os.path.join(tmp, "a.json")
            util.write_json(p, {"b": 1, "a": [1, 2, 3]})
            self.assertEqual(util.read_json(p), {"b": 1, "a": [1, 2, 3]})
            self.assertEqual(util.config_hash({"x": 1, "y": 2}), util.config_hash({"y": 2, "x": 1}))
            self.assertNotEqual(util.config_hash({"x": 1}), util.config_hash({"x": 2}))
            self.assertEqual(util.dedupe_keep_order([2, 1, 2, 3, 1]), [2, 1, 3])
            self.assertEqual(len(util.sha256_text("abc")), 64)


class TestTraceParsing(unittest.TestCase):
    def test_verbose_frame_line(self):
        line = ("frame 12 t=1234567 fresh=1 enc=4.25 ms 12345 B slot=2 wait=8000 timeout=0 "
                "period=8333 ahead=-120 ptr=640,400 vis=1 shape=1 2560x1600")
        r = trace_mod.parse_verbose_frame(line)
        self.assertIsNotNone(r)
        self.assertEqual(r["frame"], 12)
        self.assertEqual(r["t_out_us"], 1234567)
        self.assertTrue(r["fresh"])
        self.assertAlmostEqual(r["enc_ms"], 4.25)
        self.assertEqual(r["bytes"], 12345)
        self.assertEqual((r["width"], r["height"]), (2560, 1600))
        self.assertEqual((r["ptr_x"], r["ptr_y"]), (640, 400))
        self.assertEqual(r["ahead_us"], -120)
        self.assertTrue(r["visible"])
        self.assertIsNone(trace_mod.parse_verbose_frame("some unrelated stderr line"))
        r2 = trace_mod.parse_verbose_frame(line.replace("fresh=1", "fresh=0"))
        self.assertFalse(r2["fresh"])

    def test_trace_text_events_and_bad_lines(self):
        evs = [
            {"v": 1, "kind": "capture", "seq": 0, "backend": "native", "keyframe": True,
             "bytes": 1000, "t_stamp_us": 5_000_000, "fresh": True, "native_frame": 0,
             "native_t_out_us": 4_990_000, "enc_ms": 4.5,
             "native_t_enc_done_est_us": 5_000_000, "native_t_enc_start_est_us": 4_995_500},
            {"v": 1, "kind": "native_perf", "t_us": 5_000_000, "perf": {
                "fps": 120, "mbps": 18, "enc_p50": 4.0, "enc_p90": 5.0, "enc_max": 8.0,
                "acq_gap_p50": 8.3, "repeats": 0, "repeats_max": 1, "dropped": 0, "dropped_max": 0}},
            {"v": 1, "kind": "send", "seq": 0, "t_stamp_us": 5_000_000, "payload_bytes": 1000,
             "wire_bytes": 1004, "t_send_us": 5_001_200, "send_us": 400, "ok": True},
            {"ok": True, "frames": 1, "command": "media capture", "fps_actual": 120.0},
        ]
        text = "\n".join(json.dumps(e) for e in evs) + "\nnot a json line\n"
        tr = trace_mod.parse_trace_text(text)
        self.assertEqual(tr["bad_lines"], 1)
        self.assertEqual(tr["counts"].get("capture"), 1)
        self.assertEqual(tr["counts"].get("native_perf"), 1)
        self.assertEqual(tr["counts"].get("send"), 1)
        self.assertEqual(tr["counts"].get("summary"), 1)
        self.assertEqual(len(tr["summaries"]), 1)
        self.assertEqual(len(tr["events"]), 4)
        recs = runners.records_from_trace_events(tr["events"])
        self.assertEqual(len(recs), 1)
        r = recs[0]
        self.assertEqual(r["t_stamp_us"], 5_000_000)
        self.assertTrue(r["key"])
        self.assertTrue(r["fresh"])
        self.assertEqual(r["native_t_enc_done_est_us"], 5_000_000)
        np = trace_mod.native_perf_from_trace(tr["events"])
        self.assertEqual(len(np), 1)
        self.assertEqual(np[0]["t_us"], 5_000_000)
        self.assertEqual(np[0]["enc_p50_ms"], 4.0)
        self.assertEqual(np[0]["enc_p90_ms"], 5.0)
        self.assertEqual(np[0]["enc_max_ms"], 8.0)
        self.assertEqual(np[0]["acq_gap_p50_ms"], 8.3)
        self.assertEqual(np[0]["repeats_run"], 0)
        self.assertEqual(np[0]["repeats_max"], 1)

    def test_normalize_native_perf_aliases_and_empty(self):
        p = trace_mod.normalize_native_perf({"fps": 119.4, "enc_p50": 4.2, "repeats": 3,
                                             "acq_gap_p50": 8.1, "dropped": 2, "dropped_max": 5})
        self.assertEqual(p["enc_p50_ms"], 4.2)
        self.assertEqual(p["repeats_run"], 3)
        self.assertEqual(p["acq_gap_p50_ms"], 8.1)
        self.assertEqual(p["dropped"], 2)
        self.assertEqual(p["dropped_max"], 5)
        self.assertIsNone(trace_mod.normalize_native_perf({"unrelated": 1}))

    def test_logcat_timed_parsing(self):
        rows = [
            {"t_recv_us": W0 + 100, "line": "12-18 02:00:00.123  1234  5678 V DroidExtend: perf fps=119.5 mbps=17.2 latency_p50_ms=22.0 latency_p90_ms=30.0 latency_max_ms=48.0 dropped_out=0 skipped=1 net_ms=5.0 dec_ms=8.0 iq_ms=2.0 codec_ms=6.0 samples=240"},
            {"t_recv_us": W0 + 200, "line": "12-18 02:00:01.000  1234  5678 V DroidExtend: clock resync skew=50us"},
            {"t_recv_us": W0 + 300, "line": "12-18 02:00:02.000  1234  5678 V DroidExtend: handshake 2560x1600@120 skew=0us"},
            {"t_recv_us": W0 + 400, "line": "--------- beginning of main"},
        ]
        out = trace_mod.parse_logcat_timed(rows)
        self.assertEqual(len(out["perf"]), 1)
        self.assertEqual(out["perf"][0]["fps"], 119.5)
        self.assertEqual(out["perf"][0]["t_recv_us"], W0 + 100)
        self.assertEqual(len(out["events"]), 2)
        kinds = {e["kind"] for e in out["events"]}
        self.assertIn("clock_resync", kinds)
        self.assertIn("handshake", kinds)
        self.assertIsNotNone(out["handshake"])
        self.assertEqual(out["handshake"]["width"], 2560)
        se = stats_mod.summarize_events(out["events"])
        self.assertEqual(se["soft_event_count"], 1)
        self.assertEqual(se["invalid_count"], 0)
        phone = trace_mod.summarize_phone(out["perf"], out["events"])
        self.assertEqual(phone["windows"], 1)
        self.assertEqual(phone["fields"]["fps"]["mean"], 119.5)
        self.assertEqual(phone["clock_resync_count"], 1)

    def test_parse_dxu1(self):
        d = stats_mod.parse_dxu1("DXU1 119 118 15000 22")
        self.assertEqual(d["recv_fps"], 119)
        self.assertEqual(d["shown_fps"], 118)
        self.assertEqual(d["latency_ms"], 22)


class TestTraceStats(unittest.TestCase):
    def test_interval_metrics_window_and_gaps(self):
        recs = [{"t_boundary_us": 1_000_000 + i * 10_000, "t_stamp_us": 1_000_000 + i * 10_000,
                 "bytes": 100, "key": (i == 0)} for i in range(10)]
        m = trace_mod.interval_metrics(recs, 1_000_000, 1_100_000)
        self.assertEqual(m["frames_measured"], 10)
        self.assertEqual(m["frames_total"], 10)
        self.assertAlmostEqual(m["fps_overall"], 100.0)
        self.assertAlmostEqual(m["au_gap_p50_ms"], 10.0)
        self.assertEqual(m["keyframes_measured"], 1)
        self.assertEqual(m["bytes_measured"], 1000)
        self.assertEqual(m["fps_windows"], [100.0])
        self.assertEqual(m["au_bytes_p50"], 100.0)
        self.assertEqual(trace_mod.in_window(1_000_000, 1_000_000, 1_100_000), True)
        self.assertEqual(trace_mod.in_window(1_100_000, 1_000_000, 1_100_000), False)
        self.assertEqual(trace_mod.in_window(None, 1_000_000, 1_100_000), False)

    def test_fresh_metrics(self):
        recs = [{"fresh": f} for f in (True, False, False, True, True, False)]
        fm = trace_mod.fresh_metrics(recs)
        self.assertAlmostEqual(fm["ratio"], 0.5)
        self.assertEqual(fm["fresh_frames"], 3)
        self.assertEqual(fm["total_pairs"], 6)
        self.assertEqual(fm["repeat_frames"], 3)
        self.assertEqual(fm["repeats_max"], 2)
        none = trace_mod.fresh_metrics([{"fresh": None}, {}])
        self.assertIsNone(none["ratio"])
        self.assertEqual(none["total_pairs"], 0)

    def test_aligner_and_latency_segments(self):
        recs = [
            {"t_stamp_us": 10_000, "native_t_out_us": 7_000, "enc_ms": 2.0, "fresh": True},
            {"t_stamp_us": 18_000, "native_t_out_us": 16_000, "enc_ms": 1.0, "fresh": True},
        ]
        offset = trace_mod.apply_native_aligner(recs)
        self.assertEqual(offset, 2000)
        self.assertEqual(recs[0]["t_enc_done_est_us"], 9000)
        self.assertEqual(recs[0]["t_enc_start_est_us"], 7000)
        self.assertEqual(recs[1]["t_enc_done_est_us"], 18_000)
        self.assertEqual(recs[1]["t_enc_start_est_us"], 17_000)
        lat = trace_mod.latency_segments(recs)
        self.assertAlmostEqual(lat["stamp_minus_enc_done_ms"]["p50"], stats_mod.summarize([1.0, 0.0])["p50"])
        self.assertAlmostEqual(lat["enc_start_to_stamp_ms"]["max"], 3.0)
        self.assertAlmostEqual(lat["enc_duration_est_ms"]["p50"], stats_mod.summarize([2.0, 1.0])["p50"])
        # explicit estimates from the trace are kept as-is
        r3 = {"t_stamp_us": 5_000_000, "native_t_out_us": 1_000_000, "enc_ms": 4.5,
              "native_t_enc_done_est_us": 4_997_000, "native_t_enc_start_est_us": 4_992_500}
        trace_mod.apply_native_aligner([r3])
        self.assertEqual(r3["t_enc_done_est_us"], 4_997_000)
        self.assertEqual(r3["t_enc_start_est_us"], 4_992_500)
        self.assertAlmostEqual(trace_mod.latency_segments([r3])["stamp_minus_enc_done_ms"]["p50"], 3.0)

    def test_send_metrics_window(self):
        evs = [{"kind": "send", "seq": i, "t_stamp_us": 1_000_000 + i * 10_000,
                "t_send_us": 1_000_000 + i * 10_000 + 1500, "send_us": 300,
                "payload_bytes": 500, "wire_bytes": 504, "ok": True} for i in range(10)]
        evs.append({"kind": "capture", "t_stamp_us": 1_000_000})
        sm = trace_mod.send_metrics(evs, 1_000_000, 1_050_000)
        self.assertEqual(sm["count"], 10)
        self.assertEqual(sm["window_count"], 5)
        self.assertEqual(sm["ok_count"], 5)
        self.assertAlmostEqual(sm["stamp_to_send_ms"]["p50"], 1.5)
        self.assertAlmostEqual(sm["send_call_ms"]["p50"], 0.3)
        self.assertEqual(sm["payload_bytes_sum"], 2500)


class TestMetrics(unittest.TestCase):
    def test_build_metrics_full_session(self):
        m = make_session_metrics()
        h = metrics_mod.build_headline(m)
        cap = m["capture"]
        self.assertEqual(cap["frames_measured"], 480)
        self.assertAlmostEqual(cap["fps_overall"], 120.0, places=1)
        self.assertAlmostEqual(h["fresh_ratio"], 0.5, places=2)
        self.assertEqual(m["fresh"]["total_pairs"], 480)
        self.assertEqual(m["fresh"]["repeats_max"], 1)
        self.assertEqual(m["enc"]["native_perf_windows"]["count"], 4)
        self.assertFalse(m["enc"]["native_perf_windows"]["fallback_to_all_windows"])
        self.assertEqual(h["native_perf_windows"], 4)
        exp_enc_p50 = stats_mod.summarize([p["enc_p50_ms"] for p in make_native_perf()])["p50"]
        self.assertAlmostEqual(h["native_perf_enc_p50_ms_median"], exp_enc_p50, places=6)
        self.assertAlmostEqual(h["acq_gap_p50_ms"], 8.3, places=3)
        enc_vals = [r["enc_ms"] for r in make_records()[240:720]]
        self.assertAlmostEqual(h["enc_ms_p50"], stats_mod.summarize(enc_vals)["p50"], places=3)
        self.assertAlmostEqual(h["stamp_minus_enc_done_p50_ms"], 1.0, places=3)
        self.assertIsNotNone(h["enc_start_to_stamp_p50_ms"])
        self.assertAlmostEqual(h["stamp_to_send_p50_ms"], 1.5, places=3)
        self.assertAlmostEqual(h["send_call_p50_ms"], 0.3, places=3)
        self.assertEqual(h["phone_perf_windows"], 4)
        exp_p50 = stats_mod.summarize([22.0, 22.5, 22.2, 22.8])["p50"]
        self.assertAlmostEqual(h["latency_p50_ms"], exp_p50, places=6)
        self.assertAlmostEqual(h["latency_max_ms"], 50.0, places=6)
        self.assertAlmostEqual(h["net_ms_median"], 5.0, places=6)
        exp_fps = stats_mod.summarize([119.0, 119.5, 118.8, 119.2])["mean"]
        self.assertAlmostEqual(h["phone_fps_mean"], exp_fps, places=6)
        self.assertEqual(h["recv_fps_mean"], h["phone_fps_mean"])
        self.assertEqual(h["shown_fps_mean"], 118.0)
        self.assertEqual(h["dropped_out"], 3)
        self.assertEqual(h["skipped"], 6)
        self.assertIsNotNone(h["send_to_release_est_p50_ms"])
        self.assertAlmostEqual(h["send_to_release_est_p50_ms"], exp_p50 - 1.5, places=6)
        self.assertIsNotNone(h["enc_start_to_release_lower_p50_ms"])
        self.assertEqual(h["clock_resync_count"], 1)
        self.assertEqual(h["soft_event_count"], 1)
        self.assertEqual(h["invalid_event_count"], 0)
        self.assertEqual(h["event_total"], 3)
        self.assertEqual(h["startup_ms"], 120.0)
        self.assertEqual(h["first_frame_ms"], 200.0)
        self.assertEqual(h["exit_code"], 0)

    def test_validity_ok_with_soft_warning(self):
        m = make_session_metrics()
        v = metrics_mod.evaluate_validity("rust-session", m)
        self.assertTrue(v["ok"], v)
        self.assertEqual(v["reasons"], [])
        self.assertTrue(any("soft_events" in w for w in v["warnings"]), v["warnings"])

    def test_validity_invalid_events_and_no_frames(self):
        m = make_session_metrics()
        m["events"]["invalid_count"] = 1
        m["events"]["invalid_counts"] = {"behind": 1}
        m["capture"]["frames_measured"] = 0
        v = metrics_mod.evaluate_validity("rust-session", m)
        self.assertFalse(v["ok"])
        joined = " ".join(v["reasons"])
        self.assertIn("no_measured_frames", joined)
        self.assertIn("invalid_events", joined)
        self.assertIn("behind", joined)

    def test_validity_session_requires_phone_perf(self):
        m = make_session_metrics()
        m["phone"] = None
        v = metrics_mod.evaluate_validity("rust-session", m)
        self.assertFalse(v["ok"])
        self.assertIn("no_phone_perf_windows", v["reasons"])
        v2 = metrics_mod.evaluate_validity("rust-native", m)
        self.assertTrue(v2["ok"], v2)

    def test_validity_warnings_for_resources_and_trace(self):
        m = make_session_metrics()
        m["capture_meta"]["trace_bad_lines"] = 2
        m["capture_meta"]["notes"] = ["synthetic note"]
        m["resources"] = {"samples": 10, "gpu_available": False, "gpu_error": "no nvidia-smi",
                          "fallback_to_all_samples": True}
        v = metrics_mod.evaluate_validity("rust-session", m)
        self.assertFalse(v["ok"])
        self.assertIn("trace_bad_lines:2", v["reasons"])
        joined = " ".join(v["warnings"])
        self.assertIn("no_gpu_samples", joined)
        self.assertIn("resource_window_fallback_to_all_samples", joined)
        self.assertIn("synthetic note", joined)

    def test_old_native_has_no_fresh_ratio(self):
        recs = make_records(with_native=False)
        for r in recs:
            r["fresh"] = None
        m = metrics_mod.build_metrics(
            arm="old-native", warmup_s=WARMUP_S, duration_s=DURATION_S,
            window_start_us=W0, window_end_us=W1, records=recs,
            native_perf=make_native_perf(), capture_meta={"fps_target": 120})
        h = metrics_mod.build_headline(m)
        self.assertIsNone(h["fresh_ratio"])
        self.assertEqual(m["fresh"]["total_pairs"], 0)
        self.assertAlmostEqual(h["capture_fps_overall"], 120.0, places=1)
        v = metrics_mod.evaluate_validity("old-native", m)
        self.assertTrue(v["ok"], v)
        self.assertIsNone(m["phone"])

    def test_native_perf_window_fallback(self):
        recs = make_records()
        np = make_native_perf()
        for p in np:
            p["t_us"] = 1  # all before the window
        m = metrics_mod.build_metrics(
            arm="rust-native", warmup_s=WARMUP_S, duration_s=DURATION_S,
            window_start_us=W0, window_end_us=W1, records=recs, native_perf=np)
        self.assertTrue(m["enc"]["native_perf_windows"]["fallback_to_all_windows"])
        v = metrics_mod.evaluate_validity("rust-native", m)
        self.assertIn("native_perf_window_fallback_to_all", v["warnings"])

    def test_validity_fps_above_target_warning(self):
        m = make_session_metrics()
        m["capture"]["fps_windows"] = [150.0, 150.0, 150.0, 119.0, 118.0]
        v = metrics_mod.evaluate_validity("rust-session", m)
        self.assertTrue(v["ok"], v)
        self.assertIn("fps_above_110pct_target_in_3_windows", v["warnings"])
        m["capture"]["fps_windows"] = [80.0, 80.0, 120.0]
        v2 = metrics_mod.evaluate_validity("rust-session", m)
        self.assertIn("fps_below_90pct_target_in_2_windows", v2["warnings"])

    def test_mde_floors(self):
        self.assertEqual(metrics_mod.mde_floor("latency_p50_ms"), 1.0)
        self.assertEqual(metrics_mod.mde_floor("latency_p90_ms"), 2.0)
        self.assertEqual(metrics_mod.mde_floor("latency_max_ms"), 3.0)
        self.assertEqual(metrics_mod.mde_floor("gpu_util_mean"), 5.0)
        self.assertEqual(metrics_mod.mde_floor("gpu_mem_used_mean_mb"), 50.0)
        self.assertTrue(metrics_mod.lower_is_better("latency_p50_ms"))
        self.assertFalse(metrics_mod.lower_is_better("capture_fps_overall"))


class TestCompare(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="stage5-test-")
        self.addCleanup(shutil.rmtree, self.tmp, True)

    def _ab_docs(self):
        # 6 paired rounds; latency_p50 improves by ~5 ms, temperature is noise.
        a = [20.0, 20.5, 19.8, 20.2, 20.1, 20.4]
        b = [25.0, 25.4, 24.8, 25.2, 25.1, 25.3]
        ta = [60.0, 61.0, 59.0, 60.5, 60.2, 59.8]
        tb = [60.1, 60.4, 59.9, 60.2, 60.0, 60.3]
        docs = []
        for i in range(6):
            docs.append(write_round_doc(self.tmp, "rust-native", i + 1,
                                        {"latency_p50_ms": a[i], "gpu_temp_max_c": ta[i], "new_only_metric": 1.0}))
            docs.append(write_round_doc(self.tmp, "old-native", i + 1,
                                        {"latency_p50_ms": b[i], "gpu_temp_max_c": tb[i]}))
        return a, b, ta, tb

    def test_compare_docs_paired_mde_wilcoxon_hl(self):
        a, b, ta, tb = self._ab_docs()
        docs = compare_mod.load_round_docs([self.tmp])
        self.assertEqual(len(docs), 12)
        ad = compare_mod.filter_docs(docs, arm="rust-native")
        bd = compare_mod.filter_docs(docs, arm="old-native")
        self.assertEqual(len(ad), 6)
        cmp = compare_mod.compare_docs(ad, bd, label_a="rust-native", label_b="old-native", n_boot=500, seed=1)
        self.assertEqual(cmp["kind"], "ab")
        self.assertTrue(cmp["paired"])
        self.assertEqual(cmp["pairing"]["used"], "index")
        row = cmp["metrics"]["latency_p50_ms"]
        diffs = [x - y for x, y in zip(a, b)]
        sd = stats_mod.summarize(diffs)["sd"]
        self.assertAlmostEqual(row["mde_2sd"], 2 * sd, places=9)
        self.assertAlmostEqual(row["mde"], max(2 * sd, 1.0), places=9)
        self.assertEqual(row["mde_floor"], 1.0)
        self.assertAlmostEqual(row["diff"], stats_mod.summarize(diffs)["p50"], places=9)
        self.assertAlmostEqual(row["hodges_lehmann"]["estimate"], stats_mod.hodges_lehmann_paired(a, b)["estimate"], places=9)
        self.assertIn("p_value", row["test"])
        self.assertIn("ci95", row)
        self.assertTrue(row["ci_excludes_zero"])
        self.assertTrue(row["exceeds_mde"])
        self.assertFalse(row["within_noise"])
        self.assertEqual(row["noise_verdict"], "beyond_noise")
        self.assertEqual(row["decision"], "improvement")  # lower is better, A < B
        # noise metric stays within noise (floor 2 C for temp)
        rowt = cmp["metrics"]["gpu_temp_max_c"]
        self.assertEqual(rowt["mde_floor"], 2.0)
        self.assertGreaterEqual(rowt["mde"], 2.0)
        self.assertTrue(rowt["within_noise"])
        self.assertEqual(rowt["noise_verdict"], "within_noise")
        self.assertEqual(cmp["summary"]["n_within_noise"] + cmp["summary"]["n_beyond_noise"] + cmp["summary"]["n_insufficient"], len(cmp["metrics"]))
        self.assertIn("latency_p50_ms", cmp["raw_values"])
        self.assertEqual(cmp["raw_values"]["latency_p50_ms"]["a"], a)

    def test_mde_is_two_sd_when_sd_exceeds_floor(self):
        row = compare_mod.metric_row("latency_p50_ms", [10.0, 20.0, 30.0], [5.0, 5.0, 5.0], paired=True)
        sd = stats_mod.summarize([5.0, 15.0, 25.0])["sd"]
        self.assertAlmostEqual(row["mde_2sd"], 2 * sd, places=9)
        self.assertAlmostEqual(row["mde"], 2 * sd, places=9)
        self.assertGreater(row["mde"], 1.0)
        # tiny SD -> the pre-registered floor governs
        row2 = compare_mod.metric_row("latency_p90_ms", [20.0, 20.02, 20.01], [20.0, 20.0, 20.0], paired=True)
        self.assertEqual(row2["mde"], 2.0)
        self.assertEqual(row2["mde_floor"], 2.0)

    def test_insufficient_rounds_and_unpaired(self):
        write_round_doc(self.tmp, "rust-native", 1, {"latency_p50_ms": 20.0})
        write_round_doc(self.tmp, "old-native", 1, {"latency_p50_ms": 25.0})
        docs = compare_mod.load_round_docs([self.tmp])
        ad = [d for d in docs if d["arm"] == "rust-native"]
        bd = [d for d in docs if d["arm"] == "old-native"]
        cmp = compare_mod.compare_docs(ad, bd, n_boot=200)
        self.assertEqual(cmp["pairing"]["used"], "index")
        row = cmp["metrics"]["latency_p50_ms"]
        self.assertEqual(row["noise_verdict"], "insufficient_replicates")
        self.assertIsNone(row["mde"])
        self.assertIsNone(row["within_noise"])
        self.assertGreaterEqual(cmp["summary"]["n_insufficient"], 1)
        cmp2 = compare_mod.compare_docs(ad, bd, paired_by="none", n_boot=200)
        self.assertFalse(cmp2["paired"])
        self.assertEqual(cmp2["pairing"]["used"], "none")
        self.assertIsNotNone(cmp2["metrics"]["latency_p50_ms"]["diff"])

    def test_aa_halves_and_alternating(self):
        vals = [22.0, 22.2, 21.8, 22.1, 22.05, 21.95]
        for i, v in enumerate(vals):
            write_round_doc(self.tmp, "old-native", i + 1, {"latency_p50_ms": v, "gpu_temp_max_c": 60.0 + 0.1 * (i % 3)})
        docs = compare_mod.load_round_docs([self.tmp])
        aa = compare_mod.compare_aa_docs(docs, arm="old-native", method="halves", n_boot=500)
        self.assertEqual(aa["kind"], "aa")
        self.assertEqual(aa["aa"]["method"], "halves")
        self.assertEqual(aa["aa"]["group_a_round_indices"], [1, 2, 3])
        self.assertEqual(aa["aa"]["group_b_round_indices"], [4, 5, 6])
        row = aa["metrics"]["latency_p50_ms"]
        self.assertEqual(row["mde_floor"], 1.0)
        self.assertTrue(row["within_noise"], row)
        self.assertTrue(aa["summary"]["aa_noise_ok"], aa["summary"])
        self.assertEqual(aa["summary"]["n_beyond_noise"], 0)
        aa2 = compare_mod.compare_aa_docs(docs, arm="old-native", method="alternating", n_boot=500)
        self.assertEqual(aa2["aa"]["group_a_round_indices"], [1, 3, 5])
        self.assertEqual(aa2["aa"]["group_b_round_indices"], [2, 4, 6])
        with self.assertRaises(ValueError):
            compare_mod.split_aa_docs(docs[:1], method="halves")

    def test_compare_cli_and_writers(self):
        self._ab_docs()
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = stage5.main(["compare", "--out", self.tmp, "--a", "rust-native", "--b", "old-native", "--n-boot", "200", "--stem", "ab-native"])
        self.assertEqual(rc, 0, buf.getvalue())
        jp = Path(self.tmp) / "ab-native.json"
        mp = Path(self.tmp) / "ab-native.md"
        self.assertTrue(jp.is_file())
        self.assertTrue(mp.is_file())
        doc = util.read_json(str(jp))
        self.assertEqual(doc["schema"], util.SCHEMA_COMPARE)
        md = mp.read_text(encoding="utf-8")
        self.assertIn("latency_p50_ms", md)
        self.assertIn("MDE", md)
        # A/A through the CLI
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = stage5.main(["aa", "--out", self.tmp, "--arm", "old-native", "--n-boot", "200"])
        self.assertEqual(rc, 0, buf.getvalue())
        self.assertTrue((Path(self.tmp) / "aa.json").is_file())
        # auto A/B: two arms, candidate (rust) is A
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = stage5.main(["compare", "--out", self.tmp, "--n-boot", "200", "--stem", "auto"])
        self.assertEqual(rc, 0, buf.getvalue())
        auto = util.read_json(str(Path(self.tmp) / "auto.json"))
        self.assertEqual(auto["a"]["arms"], ["rust-native"])
        self.assertEqual(auto["b"]["arms"], ["old-native"])

    def test_report_cli_json_and_markdown(self):
        self._ab_docs()
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = stage5.main(["report", "--out", self.tmp, "--n-boot", "200", "--aa"])
        self.assertEqual(rc, 0, buf.getvalue())
        rep_path = Path(self.tmp) / "report.json"
        md_path = Path(self.tmp) / "report.md"
        self.assertTrue(rep_path.is_file())
        self.assertTrue(md_path.is_file())
        rep = util.read_json(str(rep_path))
        self.assertEqual(rep["schema"], util.SCHEMA_REPORT)
        self.assertEqual(rep["n_docs"], 12)
        self.assertEqual(rep["n_usable"], 12)
        self.assertIn("rust-native", rep["arms"])
        self.assertEqual(rep["arms"]["rust-native"]["n_rounds"], 6)
        md = md_path.read_text(encoding="utf-8")
        self.assertIn("rust-native", md)
        self.assertIn("old-native", md)
        self.assertIn("latency_p50_ms", md)
        names = [c.get("name") for c in rep["comparisons"]]
        self.assertIn("rust-native_vs_old-native", names)
        self.assertGreaterEqual(len(rep["aa"]), 1)

    def test_report_render_table_columns(self):
        self._ab_docs()
        docs = compare_mod.load_round_docs([self.tmp])
        ad = compare_mod.filter_docs(docs, arm="rust-native")
        bd = compare_mod.filter_docs(docs, arm="old-native")
        cmp = compare_mod.compare_docs(ad, bd, n_boot=200)
        md = compare_mod.render_compare_md(cmp)
        self.assertIn("A", md)
        self.assertIn("B", md)
        self.assertIn("MDE", md)
        self.assertIn("latency_p50_ms", md)


class TestCli(unittest.TestCase):
    def test_help_subcommands(self):
        for args in (["--help"], ["run", "--help"], ["compare", "--help"], ["aa", "--help"], ["report", "--help"], ["env", "--help"]):
            p = subprocess.run([sys.executable, os.path.join(_BENCH, "stage5.py")] + args,
                               capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=60)
            self.assertEqual(p.returncode, 0, p.stderr)
            self.assertIn("usage", (p.stdout + p.stderr).lower())
        p = subprocess.run([sys.executable, os.path.join(_BENCH, "stage5.py"), "run", "--help"],
                           capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=60)
        out = p.stdout
        for token in ("--arm", "--duration", "--warmup", "--rect", "--fps", "old-native", "rust-native", "rust-session", "native-direct"):
            self.assertIn(token, out)

    def test_settings_from_args_smoke_shape(self):
        parser = stage5.build_parser()
        a = parser.parse_args(["run", "--out", "x", "--arm", "old-native",
                               "--rect", "0,0,2560,1600", "--size", "2560x1600",
                               "--fps", "120", "--duration", "8", "--warmup", "2"])
        s = stage5._settings_from_args(a)
        self.assertEqual((s.width, s.height), (2560, 1600))
        self.assertEqual(s.rect_dict(), {"left": 0, "top": 0, "width": 2560, "height": 1600})
        self.assertEqual((s.fps, s.duration_s, s.warmup_s), (120, 8, 2))
        self.assertEqual(s.arm, "old-native")
        self.assertEqual(s.encoder_name(), "h264_nvenc")
        self.assertAlmostEqual(s.total_duration_s(), 11.0)
        cd = s.config_dict()
        self.assertEqual(cd["arm"], "old-native")
        self.assertEqual(cd["encoder_effective"], "h264_nvenc")
        s2 = copy.deepcopy(s)
        s2.arm = "nope"
        with self.assertRaises(runners.RunError):
            runners.normalize_settings(s2)

    def test_parse_arm_spec_and_pairs(self):
        self.assertEqual(compare_mod.parse_arm_spec("rust-native"), ("rust-native", None))
        self.assertEqual(compare_mod.parse_arm_spec("rust-native@run1"), ("rust-native", "run1"))
        pairs = stage5._parse_pairs(["rust-native=old-native", "rust-session:old-session"])
        self.assertEqual(pairs[0], ("rust-native", "old-native"))
        self.assertEqual(pairs[1], ("rust-session", "old-session"))

    def test_env_cli_writes_environment_json(self):
        tmp = tempfile.mkdtemp(prefix="stage5-env-")
        self.addCleanup(shutil.rmtree, tmp, True)
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = stage5.main(["env", "--repo", _ROOT, "--out", tmp, "--no-admin"])
        self.assertEqual(rc, 0, buf.getvalue())
        p = Path(tmp) / "environment.json"
        self.assertTrue(p.is_file())
        doc = util.read_json(str(p))
        self.assertEqual(doc["schema"], util.SCHEMA_ENV)
        self.assertIn("files", doc)
        self.assertIn("display", doc)
        self.assertIn("git", doc)
        self.assertIn("python", doc)
        self.assertIn("dx_app_debug", doc["files"])
        self.assertIn("droidcapture", doc["files"])
        self.assertIn("ffmpeg", doc["files"])
        self.assertIs(doc["admin_service"]["probed"], False)
        self.assertIs(doc["elevated"], False)


class TestSessionNaAndWindow(unittest.TestCase):
    def test_summarize_phone_filters_negative_sentinels(self):
        perf = make_phone_perf()
        for p in perf:
            p["net_ms"] = -1.0
            p["dec_ms"] = -1.0
        out = trace_mod.summarize_phone(perf)
        self.assertEqual(out["na_counts"].get("net_ms"), len(perf))
        self.assertEqual(out["na_counts"].get("dec_ms"), len(perf))
        self.assertIsNone(out["fields"]["net_ms"])
        self.assertIsNone(out["fields"]["dec_ms"])
        self.assertNotIn("latency_p50_ms", out["na_counts"])
        self.assertIsNotNone(out["fields"]["latency_p50_ms"])

    def test_summarize_phone_partial_negative_sentinel(self):
        perf = make_phone_perf()
        perf[0]["latency_p90_ms"] = -1.0
        out = trace_mod.summarize_phone(perf)
        self.assertEqual(out["na_counts"].get("latency_p90_ms"), 1)
        self.assertEqual(out["fields"]["latency_p90_ms"]["n"], len(perf) - 1)

    def test_na_fields_warn_in_validity(self):
        m = make_session_metrics()
        m["phone"]["na_counts"] = {"net_ms": 1, "dec_ms": 1}
        v = metrics_mod.evaluate_validity("rust-session", m)
        self.assertTrue(v["ok"], v)
        self.assertIn("phone_perf_na_fields:dec_ms,net_ms", v["warnings"])
        h = metrics_mod.build_headline(m)
        self.assertEqual(h["phone_na_field_count"], 2)

    @staticmethod
    def _metrics_with_events(events):
        return metrics_mod.build_metrics(
            arm="rust-session", warmup_s=WARMUP_S, duration_s=DURATION_S,
            window_start_us=W0, window_end_us=W1,
            records=make_records(), native_perf=make_native_perf(),
            phone_perf=make_phone_perf(), phone_events=events,
            trace_events=make_send_events(), timing=None, resources=None,
            phone_window_us=[W0, W1], dxu1=None,
            capture_meta={"fps_target": 120, "notes": []},
        )

    def test_windowed_events_ignore_startup_transient(self):
        evs = [
            {"kind": "behind", "text": "behind (input queue full), asking the host for a keyframe", "t_recv_us": W0 - 5000},
            {"kind": "clock_fix_early", "text": "clock fix (early): frames arrived early", "t_recv_us": W0 - 4000},
            {"kind": "first_frame", "text": "first frame rendered", "t_recv_us": W0 + 100000},
        ]
        m = self._metrics_with_events(evs)
        self.assertEqual(m["events"]["invalid_count"], 2)
        self.assertEqual(m["events_window"]["total"], 1)
        self.assertEqual(m["events_window"]["invalid_count"], 0)
        v = metrics_mod.evaluate_validity("rust-session", m)
        self.assertTrue(v["ok"], v)
        self.assertTrue(any(w.startswith("startup_transient_events_outside_window") for w in v["warnings"]), v["warnings"])
        self.assertIn("events_outside_measurement_window:2", v["warnings"])
        h = metrics_mod.build_headline(m)
        self.assertEqual(h["invalid_event_count"], 2)
        self.assertEqual(h["invalid_event_count_window"], 0)
        self.assertEqual(h["behind_count"], 1)
        self.assertEqual(h["behind_count_window"], 0)
        self.assertEqual(h["event_total_window"], 1)
        self.assertEqual(h["event_total"], 3)

    def test_windowed_event_invalid_inside_window_fails(self):
        evs = [
            {"kind": "behind", "text": "behind (input queue full)", "t_recv_us": W0 - 5000},
            {"kind": "behind", "text": "behind (input queue full)", "t_recv_us": W0 + 200000},
            {"kind": "clock_resync", "text": "clock resync skew=100us", "t_recv_us": W0 + 300000},
        ]
        m = self._metrics_with_events(evs)
        v = metrics_mod.evaluate_validity("rust-session", m)
        self.assertFalse(v["ok"])
        joined = " ".join(v["reasons"])
        self.assertIn("invalid_events", joined)
        self.assertIn("behind", joined)
        self.assertFalse(any(w.startswith("startup_transient_events_outside_window") for w in v["warnings"]))
        h = metrics_mod.build_headline(m)
        self.assertEqual(h["invalid_event_count_window"], 1)
        self.assertEqual(h["clock_resync_count_window"], 1)
        self.assertEqual(h["clock_resync_count"], 1)

    def test_session_init_setting_and_device_cli_flags(self):
        parser = stage5.build_parser()
        a = parser.parse_args(["run", "--out", "x", "--arm", "rust-session"])
        s = stage5._settings_from_args(a)
        self.assertEqual(s.session_init_s, 6.0)
        self.assertAlmostEqual(s.total_duration_s(), 26.0)
        self.assertIn("session_init_s", s.config_dict())
        self.assertTrue(s.session_launch)
        self.assertFalse(s.force_stop)
        self.assertEqual(s.wake_after_s, 0.0)
        a2 = parser.parse_args(["run", "--out", "x", "--arm", "rust-session",
                                "--session-init", "7.5", "--no-session-launch", "--force-stop",
                                "--wake-after", "1.5", "--device-package", "pkg.x",
                                "--device-component", "pkg.x/.Main"])
        s2 = stage5._settings_from_args(a2)
        self.assertEqual(s2.session_init_s, 7.5)
        self.assertFalse(s2.session_launch)
        self.assertTrue(s2.force_stop)
        self.assertEqual(s2.wake_after_s, 1.5)
        self.assertEqual(s2.device_package, "pkg.x")
        self.assertEqual(s2.device_component, "pkg.x/.Main")



class TestSessionSummaryTiming(unittest.TestCase):
    def test_stop_and_elapsed_from_summary(self):
        timing = {"launch_us": 0, "exit_us": 100, "exit_code": 0, "wall_ms": 32392.6, "duration_ms": 32392.6}
        summary = {"elapsed_ms": 32071, "stop": {"already_stopped": False, "capture_stop_ms": 52,
                                                      "elapsed_ms": 68, "server_stop_ms": 6, "state": "stopped"}}
        out = runners._apply_session_summary_timing(timing, summary)
        self.assertEqual(out["duration_ms"], 32071)
        self.assertEqual(out["elapsed_ms"], 32071)
        self.assertEqual(out["stop_ms"], 52)
        self.assertEqual(out["stop_detail"]["server_stop_ms"], 6)
        self.assertEqual(out["stop_detail"]["elapsed_ms"], 68)
        self.assertEqual(out["stop_detail"]["state"], "stopped")
        # media-capture summaries have no stop block and must be left untouched
        t2 = {"wall_ms": 10.0, "duration_ms": 8.0, "stop_ms": None}
        self.assertEqual(runners._apply_session_summary_timing(t2, {"duration_ms": 8.0}), t2)


if __name__ == "__main__":
    unittest.main()
