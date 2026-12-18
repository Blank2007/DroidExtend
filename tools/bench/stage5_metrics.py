"""Stage-5 round metrics assembly, headline flattening, MDE floors, validity.

Pure functions only: the runners collect raw records / parsed perf windows /
resource samples and this module turns them into one round.json "metrics"
object plus a flat numeric "headline" dict used by compare/report.
"""
from __future__ import annotations

import stats
import stage5_trace as trace

SUMMARY_KEYS = ("n", "mean", "sd", "cv_pct", "min", "p50", "p90", "p99", "max")

LATENCY_KEYS = (
    "stamp_minus_enc_done_ms", "enc_start_to_stamp_ms", "enc_duration_est_ms",
    "stamp_to_send_ms", "send_call_ms", "send_to_release_est_ms",
    "enc_start_to_release_lower_est_ms",
)

NATIVE_PERF_FIELDS = ("fps", "mbps", "enc_p50_ms", "enc_p90_ms", "enc_max_ms",
                      "acq_gap_p50_ms", "repeats_run", "repeats_max", "dropped", "dropped_max")

# Pre-registered MDE floors for noise_floor()-style MDE = max(2*SD, floor).
# Sources: contract §1/§5, Rust migration audit §10.5 (p50 1 ms / p90 2 ms / p99 +3 ms,
# fresh_ratio -2pp, capture FPS 120 +-1, startup/stop +200 ms, GPU +5pp, CPU +5pp,
# RSS +50 MB, codec +2 ms, net/iq/dec 1 ms).  Metrics not listed fall back to the
# suffix rules in mde_floor(); unknown metrics use floor 0.0 (2*SD only).
MDE_FLOORS = {
    "latency_p50_ms": 1.0, "latency_p90_ms": 2.0, "latency_max_ms": 3.0,
    "latency_max_ms_median": 3.0, "latency_max_ms_max": 3.0,
    "net_ms_median": 1.0, "iq_ms_median": 1.0, "dec_ms_median": 1.0, "codec_ms_median": 2.0,
    "stamp_minus_enc_done_p50_ms": 1.0, "stamp_minus_enc_done_p90_ms": 2.0,
    "stamp_minus_enc_done_p99_ms": 3.0, "stamp_minus_enc_done_max_ms": 3.0,
    "enc_start_to_stamp_p50_ms": 1.0, "enc_start_to_stamp_p90_ms": 2.0,
    "enc_start_to_stamp_p99_ms": 3.0, "enc_start_to_stamp_max_ms": 3.0,
    "enc_duration_est_p50_ms": 1.0, "enc_duration_est_p90_ms": 2.0,
    "stamp_to_send_p50_ms": 0.5, "stamp_to_send_p90_ms": 1.0, "stamp_to_send_max_ms": 1.0,
    "send_call_p50_ms": 0.5, "send_call_p90_ms": 1.0,
    "send_to_release_est_p50_ms": 1.0, "send_to_release_est_p90_ms": 2.0,
    "enc_start_to_release_lower_p50_ms": 1.0, "enc_start_to_release_lower_p90_ms": 2.0,
    "enc_ms_p50": 1.0, "enc_ms_p90": 2.0, "enc_ms_p99": 3.0, "enc_ms_max": 3.0, "enc_ms_mean": 1.0,
    "native_perf_enc_p50_ms_median": 1.0, "native_perf_enc_p90_ms_median": 2.0,
    "native_perf_enc_max_ms_max": 3.0, "native_perf_enc_p50_ms_mean": 1.0,
    "native_perf_acq_gap_p50_ms_median": 1.0, "acq_gap_p50_ms": 1.0,
    "au_gap_p50_ms": 1.0, "au_gap_p90_ms": 2.0, "au_gap_p99_ms": 3.0, "au_gap_max_ms": 3.0,
    "capture_fps_overall": 0.5, "capture_fps_window_mean": 0.5, "capture_fps_window_min": 0.5,
    "capture_fps_window_max": 0.5, "capture_gap_span_fps": 0.5,
    "fresh_ratio": 0.02, "au_same_stamp_fraction": 0.02,
    "recv_fps_mean": 1.0, "shown_fps_mean": 1.0, "phone_fps_mean": 1.0,
    "gpu_util_mean": 5.0, "gpu_util_p90": 5.0, "gpu_util_max": 5.0,
    "gpu_mem_used_mean_mb": 50.0, "gpu_mem_used_max_mb": 50.0,
    "gpu_power_mean_w": 5.0, "gpu_power_max_w": 5.0,
    "gpu_temp_mean_c": 2.0, "gpu_temp_max_c": 2.0,
    "cpu_total_mean_pct": 5.0, "cpu_total_p90_pct": 5.0,
    "cpu_targets_mean_pct": 5.0, "cpu_host_mean_pct": 5.0,
    "rss_total_mean_mb": 50.0, "rss_total_max_mb": 50.0,
    "rss_targets_mean_mb": 50.0, "rss_host_mean_mb": 50.0,
    "system_cpu_mean_pct": 5.0,
    "startup_ms": 200.0, "first_frame_ms": 200.0, "stop_ms": 200.0, "wall_ms": 200.0,
    "repeats_max": 1.0, "repeats_runs": 1.0, "repeat_frames": 1.0,
    "native_perf_repeats_max": 1.0, "native_perf_repeats_run_last": 1.0,
    "dropped": 1.0, "dropped_max": 1.0, "dropped_out": 1.0, "skipped": 1.0,
    "capture_keyframes": 1.0, "clock_resync_count": 0.0, "clock_fix_count": 0.0,
    "hard_event_count": 1.0, "invalid_event_count": 1.0, "warning_event_count": 1.0,
}

DEFAULT_COMPARE_METRICS = [
    "latency_p50_ms", "latency_p90_ms", "latency_max_ms",
    "net_ms_median", "iq_ms_median", "codec_ms_median", "dec_ms_median",
    "recv_fps_mean", "shown_fps_mean",
    "capture_fps_overall", "capture_fps_window_mean", "capture_fps_window_min", "capture_mbps_mean",
    "fresh_ratio", "repeats_max", "au_gap_p50_ms", "au_gap_p90_ms",
    "enc_ms_p50", "enc_ms_p90", "enc_ms_p99", "enc_ms_max",
    "native_perf_enc_p50_ms_median", "native_perf_enc_p90_ms_median",
    "native_perf_enc_max_ms_max", "acq_gap_p50_ms",
    "startup_ms", "first_frame_ms", "stop_ms",
    "stamp_minus_enc_done_p50_ms", "enc_start_to_stamp_p50_ms", "stamp_to_send_p50_ms",
    "send_to_release_est_p50_ms", "enc_start_to_release_lower_p50_ms",
    "enc_start_to_release_lower_p90_ms",
    "gpu_util_mean", "gpu_mem_used_mean_mb", "gpu_power_mean_w", "gpu_temp_max_c",
    "cpu_total_mean_pct", "rss_total_mean_mb",
    "dropped", "dropped_out", "skipped", "clock_resync_count",
]

# Metrics where a larger value is better; everything else defaults to lower-is-better.
HIGHER_IS_BETTER = frozenset({
    "capture_fps_overall", "capture_fps_window_mean", "capture_fps_window_min",
    "capture_fps_window_max", "capture_gap_span_fps", "capture_mbps_mean",
    "fresh_ratio", "recv_fps_mean", "shown_fps_mean", "phone_fps_mean", "phone_mbps_mean",
    "native_perf_fps", "native_perf_mbps", "capture_keyframes", "capture_frames",
    "au_same_stamp_fraction",
})


def lower_is_better(metric):
    return metric not in HIGHER_IS_BETTER


def mde_floor(metric):
    """Pre-registered minimum detectable effect floor for a headline metric."""
    if metric in MDE_FLOORS:
        return float(MDE_FLOORS[metric])
    m = metric or ""
    if m.endswith(("_p50_ms", "_median")):
        return 1.0
    if m.endswith("_p90_ms"):
        return 2.0
    if m.endswith(("_p99_ms", "_max_ms", "_max")):
        return 3.0
    if m.endswith("_pct"):
        return 5.0
    if m.endswith("_mb"):
        return 50.0
    if m.endswith("_fps"):
        return 1.0
    if m.endswith("_mbps"):
        return 2.0
    return 0.0


def _summary_or_none(values):
    s = stats.summarize(values)
    return s if s.get("n") else None


def _np_time(p):
    t = p.get("t_us")
    return t if t is not None else p.get("t_recv_us")


def _fields_summary(perf_list):
    out = {}
    for field in NATIVE_PERF_FIELDS:
        vals = [float(p[field]) for p in perf_list if p.get(field) is not None]
        out[field] = stats.summarize(vals) if vals else None
    return out


def build_metrics(*, arm, warmup_s, duration_s, window_start_us, window_end_us,
                  records, native_perf=None, phone_perf=None, phone_events=None,
                  trace_events=None, timing=None, resources=None,
                  phone_window_us=None, dxu1=None, capture_meta=None):
    """Assemble the full per-round metrics object."""
    records = list(records or [])
    native_perf = list(native_perf or [])
    phone_perf = list(phone_perf or [])
    phone_events = list(phone_events or [])
    w0, w1 = window_start_us, window_end_us
    trace.apply_native_aligner(records)

    cap = trace.interval_metrics(records, w0, w1)
    sel = [r for r in records if trace.in_window(trace._boundary(r), w0, w1)]
    fresh = trace.fresh_metrics(sel)
    enc_au = trace.enc_per_au(sel)
    latency = trace.latency_segments(records, w0, w1)
    latency = {k: (latency.get(k) or None) for k in LATENCY_KEYS}

    np_all = native_perf
    np_win = [p for p in np_all if trace.in_window(_np_time(p), w0, w1)]
    np_fb = False
    if not np_win and np_all:
        np_fb = True
        np_win = list(np_all)
    np_fields = _fields_summary(np_win)
    np_summary = {"count": len(np_win), "count_all": len(np_all),
                  "fallback_to_all_windows": np_fb, "fields": np_fields}
    def np_last(field):
        vals = [p.get(field) for p in np_win if p.get(field) is not None]
        return vals[-1] if vals else None
    def np_val(field, stat):
        f = np_fields.get(field)
        return f.get(stat) if f else None
    native = {
        "windows": len(np_win), "windows_all": len(np_all), "fallback_to_all_windows": np_fb,
        "acq_gap_p50_ms": np_val("acq_gap_p50_ms", "p50"),
        "dropped": np_last("dropped"), "dropped_last": np_last("dropped"),
        "dropped_max": np_val("dropped_max", "max") if np_fields.get("dropped_max") else np_val("dropped", "max"),
        "repeats_run_last": np_last("repeats_run"), "repeats_max": np_val("repeats_max", "max"),
        "fps_median": np_val("fps", "p50"), "mbps_median": np_val("mbps", "p50"),
    }

    sends = None
    if trace_events:
        sends = trace.send_metrics(trace_events, w0, w1)
        latency["stamp_to_send_ms"] = sends.get("stamp_to_send_ms")
        latency["send_call_ms"] = sends.get("send_call_ms")

    phone = None
    if phone_perf or phone_events or dxu1:
        phone = trace.summarize_phone(phone_perf, phone_events, dxu1)
        pf = phone["fields"]
        if sends and sends.get("stamp_to_send_ms") and (pf.get("latency_p50_ms") or pf.get("latency_p90_ms")):
            s2s = sends["stamp_to_send_ms"]
            est = {}
            lower = {}
            for stat in ("p50", "p90"):
                lat_s = pf.get("latency_p50_ms" if stat == "p50" else "latency_p90_ms")
                if lat_s and s2s.get(stat) is not None:
                    est[stat] = lat_s["p50"] - s2s[stat]
                es2st = latency.get("enc_start_to_stamp_ms")
                if lat_s and es2st and es2st.get(stat) is not None:
                    lower[stat] = lat_s["p50"] + es2st[stat]
            if est:
                latency["send_to_release_est_ms"] = dict(est, estimate=True,
                    note="phone latency (median of 2s-window p50/p90) minus host stamp->send (same stat); not frame-paired")
            if lower:
                latency["enc_start_to_release_lower_est_ms"] = dict(lower, estimate=True,
                    note="phone latency (median of 2s-window p50/p90) plus host enc_start->stamp (same stat); lower-bound estimate, not frame-paired")

    def _event_clock(evs):
        summary = stats.summarize_events(evs)
        cnt = summary.get("counts") or {}
        clk = {
            "resync_count": int(cnt.get("clock_resync", 0)),
            "fix_count": int(cnt.get("clock_fix", 0) + cnt.get("clock_fix_early", 0)),
            "behind_count": int(cnt.get("behind", 0)),
        }
        return summary, clk

    events_summary, clock = _event_clock(phone_events)
    # Events whose host receipt time falls inside the measurement window. Startup transients
    # (app start, first handshake, first-frame queue fill) only appear in the all-session summary.
    events_window = None
    clock_window = None
    if (phone_window_us and len(phone_window_us) == 2 and None not in phone_window_us
            and any(isinstance(e, dict) and e.get("t_recv_us") is not None for e in phone_events)):
        pw0, pw1 = phone_window_us
        win_events = [e for e in phone_events if trace.in_window(e.get("t_recv_us"), pw0, pw1)]
        events_window, clock_window = _event_clock(win_events)
    timing = dict(timing or {})
    out = {
        "window": {"warmup_s": float(warmup_s), "duration_s": float(duration_s),
                   "window_start_us": w0, "window_end_us": w1,
                   "phone_window_us": phone_window_us},
        "capture": cap,
        "fresh": fresh,
        "enc": {"per_au": enc_au, "native_perf_windows": np_summary},
        "native": native,
        "timing": timing,
        "latency": latency,
        "sends": sends,
        "phone": phone,
        "resources": resources,
        "events": events_summary,
        "clock": clock,
        "events_window": events_window,
        "clock_window": clock_window,
        "capture_meta": capture_meta or {},
    }
    return out


def _get(d, *path, default=None):
    cur = d
    for k in path:
        if not isinstance(cur, dict):
            return default
        cur = cur.get(k)
        if cur is None:
            return default
    return cur


def _lat_stat(lat, key, stat):
    s = (lat or {}).get(key)
    if not isinstance(s, dict):
        return None
    v = s.get(stat)
    return v


def build_headline(m):
    """Flatten metrics to a comparable {metric: number|None} dict."""
    h = {}
    c = m.get("capture") or {}
    h.update({
        "capture_fps_overall": c.get("fps_overall"),
        "capture_fps_window_mean": c.get("fps_window_mean"),
        "capture_fps_window_min": c.get("fps_window_min"),
        "capture_fps_window_max": c.get("fps_window_max"),
        "capture_gap_span_fps": c.get("gap_span_fps"),
        "capture_mbps_mean": c.get("mbps_mean"),
        "capture_frames": c.get("frames_measured"),
        "capture_frames_total": c.get("frames_total"),
        "capture_keyframes": c.get("keyframes_measured"),
        "capture_keyframe_ratio": c.get("keyframe_ratio"),
        "capture_bytes_measured": c.get("bytes_measured"),
        "au_gap_p50_ms": c.get("au_gap_p50_ms"),
        "au_gap_p90_ms": c.get("au_gap_p90_ms"),
        "au_gap_p99_ms": c.get("au_gap_p99_ms"),
        "au_gap_max_ms": c.get("au_gap_max_ms"),
        "au_gap_mean_ms": c.get("au_gap_mean_ms"),
        "au_bytes_p50": _get(c, "au_bytes", "p50"),
        "au_bytes_mean": _get(c, "au_bytes", "mean"),
        "au_same_stamp_fraction": c.get("same_stamp_fraction"),
    })
    f = m.get("fresh") or {}
    h.update({
        "fresh_ratio": f.get("ratio"), "fresh_frames": f.get("fresh_frames"),
        "fresh_total_pairs": f.get("total_pairs"), "repeat_frames": f.get("repeat_frames"),
        "repeats_runs": f.get("repeats_runs"), "repeats_max": f.get("repeats_max"),
    })
    e = (m.get("enc") or {}).get("per_au") or {}
    h.update({
        "enc_ms_p50": e.get("p50"), "enc_ms_p90": e.get("p90"), "enc_ms_p99": e.get("p99"),
        "enc_ms_max": e.get("max"), "enc_ms_mean": e.get("mean"), "enc_ms_count": e.get("n"),
    })
    npw = (m.get("enc") or {}).get("native_perf_windows") or {}
    npf = npw.get("fields") or {}
    def npv(name, stat):
        x = npf.get(name)
        return x.get(stat) if x else None
    h.update({
        "native_perf_windows": npw.get("count"),
        "native_perf_fps_mean": npv("fps", "mean"),
        "native_perf_fps_median": npv("fps", "p50"),
        "native_perf_mbps_mean": npv("mbps", "mean"),
        "native_perf_enc_p50_ms_median": npv("enc_p50_ms", "p50"),
        "native_perf_enc_p50_ms_mean": npv("enc_p50_ms", "mean"),
        "native_perf_enc_p90_ms_median": npv("enc_p90_ms", "p50"),
        "native_perf_enc_max_ms_max": npv("enc_max_ms", "max"),
        "native_perf_enc_max_ms_median": npv("enc_max_ms", "p50"),
        "native_perf_acq_gap_p50_ms_median": npv("acq_gap_p50_ms", "p50"),
        "acq_gap_p50_ms": npv("acq_gap_p50_ms", "p50"),
        "native_perf_repeats_run_last": _get(m, "native", "repeats_run_last"),
        "native_perf_repeats_max": _get(m, "native", "repeats_max"),
        "native_perf_dropped_last": _get(m, "native", "dropped"),
        "native_perf_dropped_max": _get(m, "native", "dropped_max"),
        "dropped": _get(m, "native", "dropped"),
        "dropped_max": _get(m, "native", "dropped_max"),
    })
    t = m.get("timing") or {}
    for k in ("startup_ms", "first_frame_ms", "stop_ms", "wall_ms", "duration_ms", "exit_code"):
        h[k] = t.get(k)
    lat = m.get("latency") or {}
    for key, prefix in (
        ("stamp_minus_enc_done_ms", "stamp_minus_enc_done"),
        ("enc_start_to_stamp_ms", "enc_start_to_stamp"),
        ("enc_duration_est_ms", "enc_duration_est"),
        ("stamp_to_send_ms", "stamp_to_send"),
        ("send_call_ms", "send_call"),
        ("send_to_release_est_ms", "send_to_release_est"),
        ("enc_start_to_release_lower_est_ms", "enc_start_to_release_lower"),
    ):
        s = lat.get(key)
        if not isinstance(s, dict):
            continue
        for stat in ("p50", "p90", "p99", "max"):
            if s.get(stat) is not None:
                h["%s_%s_ms" % (prefix, stat)] = s.get(stat)
        if s.get("mean") is not None:
            h["%s_mean_ms" % prefix] = s.get("mean")

    phone = m.get("phone")
    if phone:
        pf = phone.get("fields") or {}
        def pv(name, stat):
            x = pf.get(name)
            return x.get(stat) if x else None
        h.update({
            "phone_perf_windows": phone.get("windows"),
            "latency_p50_ms": pv("latency_p50_ms", "p50"),
            "latency_p90_ms": pv("latency_p90_ms", "p50"),
            "latency_max_ms": pv("latency_max_ms", "max"),
            "latency_max_ms_median": pv("latency_max_ms", "p50"),
            "latency_max_ms_max": pv("latency_max_ms", "max"),
            "net_ms_median": pv("net_ms", "p50"), "iq_ms_median": pv("iq_ms", "p50"),
            "codec_ms_median": pv("codec_ms", "p50"), "dec_ms_median": pv("dec_ms", "p50"),
            "net_ms_mean": pv("net_ms", "mean"), "iq_ms_mean": pv("iq_ms", "mean"),
            "codec_ms_mean": pv("codec_ms", "mean"), "dec_ms_mean": pv("dec_ms", "mean"),
            "phone_fps_mean": pv("fps", "mean"), "phone_fps_median": pv("fps", "p50"),
            "phone_mbps_mean": pv("mbps", "mean"),
            "recv_fps_mean": phone.get("recv_fps_mean"), "recv_fps_median": phone.get("recv_fps_median"),
            "shown_fps_mean": phone.get("shown_fps_mean"), "shown_fps_median": phone.get("shown_fps_median"),
            "dropped_out": phone.get("dropped_out_delta"), "skipped": phone.get("skipped_delta"),
            "dropped_out_last": phone.get("dropped_out_last"), "skipped_last": phone.get("skipped_last"),
            "phone_dropped_flag_windows": phone.get("dropped_flag_windows"),
            "clock_resync_count": phone.get("clock_resync_count"),
            "clock_fix_count": phone.get("clock_fix_count"),
            "phone_na_field_count": len(phone.get("na_counts") or {}),
        })
    ev = m.get("events") or {}
    h.update({
        "event_total": ev.get("total", 0),
        "hard_event_count": ev.get("hard_event_count", 0),
        "invalid_event_count": ev.get("invalid_count", 0),
        "soft_event_count": ev.get("soft_event_count", 0),
        "warning_event_count": ev.get("warning_count", 0),
        "clock_resync_count": _get(m, "clock", "resync_count", default=0),
        "clock_fix_count": _get(m, "clock", "fix_count", default=0),
    })
    evw = m.get("events_window") or {}
    clw = m.get("clock_window") or {}
    h.update({
        "event_total_window": evw.get("total"),
        "hard_event_count_window": evw.get("hard_event_count"),
        "invalid_event_count_window": evw.get("invalid_count"),
        "soft_event_count_window": evw.get("soft_event_count"),
        "warning_event_count_window": evw.get("warning_count"),
        "clock_resync_count_window": clw.get("resync_count"),
        "clock_fix_count_window": clw.get("fix_count"),
        "behind_count_window": clw.get("behind_count"),
        "behind_count": _get(m, "clock", "behind_count", default=0),
    })
    r = m.get("resources") or {}
    gpu = r.get("gpu")
    if gpu:
        def gv(name, stat):
            x = gpu.get(name)
            return x.get(stat) if x else None
        h.update({
            "gpu_samples": gpu.get("samples"),
            "gpu_util_mean": gv("util_pct", "mean"), "gpu_util_p90": gv("util_pct", "p90"),
            "gpu_util_max": gv("util_pct", "max"),
            "gpu_mem_used_mean_mb": gv("mem_used_mb", "mean"), "gpu_mem_used_max_mb": gv("mem_used_mb", "max"),
            "gpu_mem_util_mean_pct": gv("mem_util_pct", "mean"),
            "gpu_power_mean_w": gv("power_w", "mean"), "gpu_power_max_w": gv("power_w", "max"),
            "gpu_temp_mean_c": gv("temp_c", "mean"), "gpu_temp_max_c": gv("temp_c", "max"),
            "gpu_clock_graphics_mean_mhz": gv("clock_graphics_mhz", "mean"),
        })
    cpu = r.get("cpu")
    if cpu:
        def cv(x, stat):
            return x.get(stat) if isinstance(x, dict) else None
        h.update({
            "cpu_samples": r.get("samples"),
            "cpu_total_mean_pct": cv(cpu.get("all_pct"), "mean"),
            "cpu_total_p90_pct": cv(cpu.get("all_pct"), "p90"),
            "cpu_targets_mean_pct": cv(cpu.get("targets_pct"), "mean"),
            "cpu_targets_p90_pct": cv(cpu.get("targets_pct"), "p90"),
            "cpu_host_mean_pct": cv(cpu.get("host_pct"), "mean"),
            "rss_total_mean_mb": cv(cpu.get("rss_all_mb"), "mean"),
            "rss_total_max_mb": cv(cpu.get("rss_all_mb"), "max"),
            "rss_targets_mean_mb": cv(cpu.get("rss_targets_mb"), "mean"),
            "rss_targets_max_mb": cv(cpu.get("rss_targets_mb"), "max"),
            "rss_host_mean_mb": cv(cpu.get("rss_host_mb"), "mean"),
            "rss_host_max_mb": cv(cpu.get("rss_host_mb"), "max"),
            "system_cpu_mean_pct": cv(cpu.get("system_pct"), "mean"),
        })
        for name, slot in (cpu.get("by_name") or {}).items():
            key = slot.get("key") or name
            h["cpu_%s_mean_pct" % key] = cv(slot.get("pct"), "mean")
            h["cpu_%s_p90_pct" % key] = cv(slot.get("pct"), "p90")
            h["rss_%s_mean_mb" % key] = cv(slot.get("rss_mb"), "mean")
            h["rss_%s_max_mb" % key] = cv(slot.get("rss_mb"), "max")
    return h


def evaluate_validity(arm, metrics):
    """Hard invalid-round reasons plus soft warnings (audit §10.5 rules)."""
    reasons = []
    warnings = []
    c = metrics.get("capture") or {}
    if not c.get("frames_measured"):
        reasons.append("no_measured_frames")
    ev_all = metrics.get("events") or {}
    ev_w = metrics.get("events_window")
    ev = ev_w if ev_w is not None else ev_all
    if ev.get("invalid_count"):
        reasons.append("invalid_events:%s" % (ev.get("invalid_counts") or {}))
    elif ev_w is not None and ev_all.get("invalid_count"):
        warnings.append("startup_transient_events_outside_window:%s" % (ev_all.get("invalid_counts") or {}))
    if ev_w is not None and ev_all.get("total", 0) > ev.get("total", 0):
        warnings.append("events_outside_measurement_window:%d" % (ev_all.get("total", 0) - ev.get("total", 0)))
    ph = metrics.get("phone")
    if ph and ph.get("na_counts"):
        warnings.append("phone_perf_na_fields:%s" % ",".join(sorted(ph["na_counts"])))
    if "session" in (arm or ""):
        if not ph or not ph.get("windows"):
            reasons.append("no_phone_perf_windows")
        elif ph.get("windows", 0) < 2:
            warnings.append("only_one_phone_perf_window")
    if ev.get("soft_event_count"):
        warnings.append("soft_events:%s" % (ev.get("soft_counts") or {}))
    if ev.get("warning_count"):
        warnings.append("warning_events:%s" % (ev.get("warning_counts") or {}))
    if metrics.get("capture_meta", {}).get("trace_bad_lines"):
        reasons.append("trace_bad_lines:%s" % metrics["capture_meta"]["trace_bad_lines"])
    r = metrics.get("resources") or {}
    if r.get("samples") and not r.get("gpu_available"):
        warnings.append("no_gpu_samples:%s" % (r.get("gpu_error") or "nvidia-smi unavailable"))
    if r.get("fallback_to_all_samples"):
        warnings.append("resource_window_fallback_to_all_samples")
    w = c.get("fps_windows") or []
    fps_target = metrics.get("capture_meta", {}).get("fps_target")
    if w and fps_target:
        low = [x for x in w if x < 0.9 * float(fps_target)]
        if low:
            warnings.append("fps_below_90pct_target_in_%d_windows" % len(low))
        high = [x for x in w if x > 1.1 * float(fps_target)]
        if high:
            warnings.append("fps_above_110pct_target_in_%d_windows" % len(high))
    npw = (metrics.get("enc") or {}).get("native_perf_windows") or {}
    if npw.get("fallback_to_all_windows"):
        warnings.append("native_perf_window_fallback_to_all")
    if (metrics.get("native") or {}).get("windows") == 0:
        warnings.append("no_native_perf_windows_in_measurement_window")
    for note in metrics.get("capture_meta", {}).get("notes") or []:
        warnings.append(note)
    return {"ok": not reasons, "reasons": reasons, "warnings": warnings}
