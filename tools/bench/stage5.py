#!/usr/bin/env python3
"""Stage-5 bench CLI: env / run / compare / aa / report (stdlib only).

Subcommands
  env      capture an environment JSON (tool hashes, git, GPU, display, Python)
  run      run ONE bench round for an arm; writes <out>/<arm>-rNN[-tag]/round.json
           plus raw trace/logcat/stderr artifacts
  compare  A/B or auto A/A comparison of round.json docs (stats from stats.py)
  aa       A/A noise check: split one arm's rounds into two groups and compare
  report   aggregate a bench dir into report.md + report.json

Arms
  old-native, old-ddagrab, old-gdigrab   legacy Python host/capture.py Capture (in-process)
  native-direct                          DroidCapture.exe --verbose (per-AU fresh/enc baseline)
  rust-native, rust-ddagrab, rust-gdigrab dx-app media capture --json --trace
  rust-session                           dx-app session run + adb logcat phone perf
  old-session                            exploratory, not implemented

Examples (PowerShell, from the repo root)
  python tools/bench/stage5.py env --repo . --out tools/tmp/stage5-bench/env
  python tools/bench/stage5.py run --arm old-native --out tools/tmp/stage5-bench/smoke --round-index 1 --rect 0,0,2560,1600 --size 2560x1600 --fps 120 --duration 8 --warmup 2
  python tools/bench/stage5.py run --arm native-direct --out tools/tmp/stage5-bench/smoke --round-index 1 --rect 0,0,2560,1600 --size 2560x1600 --fps 120 --duration 8 --warmup 2
  python tools/bench/stage5.py run --arm rust-native --out tools/tmp/stage5-bench/smoke --round-index 1 --rect 0,0,2560,1600 --size 2560x1600 --fps 120 --duration 8 --warmup 2
  python tools/bench/stage5.py aa --out tools/tmp/stage5-bench/smoke --arm old-native --method halves
  python tools/bench/stage5.py compare --out tools/tmp/stage5-bench/smoke --a rust-native --b old-native --stem ab-native
  python tools/bench/stage5.py report --out tools/tmp/stage5-bench/smoke --aa

Notes
  * Everything is real hardware I/O only in "run": no admin service, no display changes.
  * A/B: A = candidate (new), B = baseline (old); diff = A - B. MDE = max(2*SD, floor).
  * Only valid rounds take part in compare/report (use --include-invalid to allow invalid).
  * The stage-5 CLI lives next to stats.py; run it as a script so imports resolve.
"""
from __future__ import annotations

import argparse
import ctypes
import json
import os
import shlex
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import stage5_compare as compare_mod
import stage5_report as report_mod
import stage5_runners as runners
from stage5_monitor import DEFAULT_PROC_NAMES, _query_gpu, resolve_nvidia_smi
from stage5_runners import RunError, RunSettings
from stage5_util import TOOL_VERSION, parse_rect, parse_size, write_json

DEFAULT_WIDTH = 2560
DEFAULT_HEIGHT = 1600


# --------------------------------------------------------------------------
# env
# --------------------------------------------------------------------------
def _env_file_map(repo):
    repo = Path(repo)
    rel = {
        "dx_app_debug": "rust/target/debug/dx-app.exe",
        "dx_app_release": "rust/target/release/dx-app.exe",
        "droidcapture": "tools/native/DroidCapture.exe",
        "ffmpeg": "tools/ffmpeg/bin/ffmpeg.exe",
        "adb": "tools/platform-tools/adb.exe",
        "apk_dist": "dist/DroidExtend.apk",
        "apk_dist_unsigned": "dist/DroidExtend-unsigned.apk",
        "apk_android_base": "android/build/base.apk",
        "apk_android_unsigned": "android/build/unsigned.apk",
        "apk_android_aligned": "android/build/aligned.apk",
        "host_capture": "host/capture.py",
        "host_clock": "host/clock.py",
        "bench_stats": "tools/bench/stats.py",
        "bench_stage5": "tools/bench/stage5.py",
        "stage5_contract": "tools/tmp/stage5-contract.md",
    }
    return {k: str(repo / v) for k, v in rel.items()}


def _is_elevated():
    try:
        return bool(ctypes.windll.shell32.IsUserAnAdmin())
    except Exception:
        return None


def _admin_status(no_admin, admin_port):
    if no_admin or not admin_port:
        return {"configured": bool(admin_port) and not no_admin, "probed": False, "ok": None,
                "available": None,
                "note": "not probed: stage5 env never starts admin_service; pass --admin-port (and not --no-admin) to ping an already-running service"}
    try:
        import env as bench_env  # existing tools/bench/env.py, read-only use
        return bench_env.admin_service_ping(int(admin_port))
    except Exception as exc:
        return {"configured": True, "probed": True, "ok": False, "error": "%s: %s" % (type(exc).__name__, exc)}


def cmd_env(args):
    repo = Path(args.repo).resolve()
    out = Path(args.out)
    if not repo.is_dir():
        print("error: repo not found: %s" % repo, file=sys.stderr)
        return 2
    nvsmi = resolve_nvidia_smi()
    gpu = None
    gpu_error = None
    try:
        gpu = _query_gpu(nvsmi, 0, timeout=4.0) if nvsmi else None
    except Exception as exc:
        gpu_error = "%s: %s" % (type(exc).__name__, exc)
    doc = runners.collect_environment(repo, _env_file_map(repo), gpu=gpu, display=True)
    doc.update({
        "schema": "droidextend.bench.stage5.env/1",
        "tool_version": TOOL_VERSION,
        "cpu_count": os.cpu_count(),
        "elevated": _is_elevated(),
        "admin_service": _admin_status(getattr(args, "no_admin", False), getattr(args, "admin_port", None)),
        "gpu_error": gpu_error,
        "nvidia_smi": str(nvsmi or ""),
    })
    out.mkdir(parents=True, exist_ok=True)
    path = out / "environment.json"
    write_json(path, doc)
    files = doc.get("files") or {}
    print("env written: %s" % path)
    print("python=%s platform=%s elevated=%s" % (doc["python"]["version"], doc["platform"], doc.get("elevated")))
    print("git=%s@%s dirty=%s" % ((doc.get("git") or {}).get("branch"), (doc.get("git") or {}).get("head"),
                                  (doc.get("git") or {}).get("dirty")))
    for k in ("dx_app_debug", "dx_app_release", "droidcapture", "ffmpeg", "adb", "apk_dist"):
        rec = files.get(k) or {}
        print("  %-16s %s" % (k, ("%s  sha256=%s" % ((rec.get("sha256") or "")[:16], rec.get("size"))) if rec.get("exists") else "MISSING %s" % rec.get("path")))
    print("gpu=%s" % (("%s util=%s%% mem=%sMB" % (gpu.get("name"), gpu.get("util_pct"), gpu.get("mem_used_mb"))) if gpu else "null (%s)" % (gpu_error or "nvidia-smi unavailable")))
    disp = doc.get("display")
    if isinstance(disp, list):
        print("displays=%d: %s" % (len(disp), "; ".join("%s %sx%s @%s,%s%s" % (d.get("device"), d.get("width"), d.get("height"), d.get("left"), d.get("top"), " primary" if d.get("primary") else "") for d in disp)))
    return 0


# --------------------------------------------------------------------------
# run
# --------------------------------------------------------------------------
def _add_common_run_args(p):
    p.add_argument("--repo", default=".", help="repo root (default: current directory)")
    p.add_argument("--out", required=True, help="bench output directory; round dir = <out>/<arm>-rNN[-tag]")
    p.add_argument("--round-index", type=int, default=1, help="round number N (1-based; default 1)")
    p.add_argument("--tag", default="", help="optional tag suffix for the round dir (letters/digits/_.-)")
    p.add_argument("--overwrite", action="store_true", help="replace an existing round dir <out>/<arm>-rNN[-tag]")
    p.add_argument("--width", type=int, default=None, help="capture width (default 2560 or rect width)")
    p.add_argument("--height", type=int, default=None, help="capture height (default 1600 or rect height)")
    p.add_argument("--size", default=None, help="WxH shorthand for --width/--height (e.g. 2560x1600)")
    p.add_argument("--fps", type=int, default=120, help="target capture fps (default 120)")
    p.add_argument("--duration", type=float, default=20.0, help="measurement window seconds after warmup (default 20)")
    p.add_argument("--warmup", type=float, default=5.0, help="warmup seconds before the measurement window (default 5)")
    p.add_argument("--rect", default=None, help="capture rectangle X,Y,W,H (default 0,0,width,height)")
    p.add_argument("--encoder", default="", help="encoder name (default h264_nvenc / hevc_nvenc from --codec)")
    p.add_argument("--codec", default="h264", help="codec h264|hevc (default h264)")
    p.add_argument("--quality", type=int, default=20, help="quality/CQ (default 20)")
    p.add_argument("--bitrate", type=float, default=20.0, help="bitrate Mbps (default 20)")
    p.add_argument("--rate-control", default="vbr", choices=["vbr", "cbr"], help="default vbr")
    p.add_argument("--preset", default="p1", help="preset (native: P number or fast..slow; default p1)")
    p.add_argument("--gop", type=int, default=None, help="GOP size (optional; default codec/backend default)")
    p.add_argument("--draw-mouse", action="store_true", help="draw pointer in capture (default off)")
    p.add_argument("--spatial-aq", action="store_true", help="old arms: spatial_aq cfg flag (default off)")
    p.add_argument("--adapter", type=int, default=None, help="DXGI adapter index override (native arms)")
    p.add_argument("--output", type=int, default=None, help="DXGI output index override (native arms)")
    p.add_argument("--dda-adapter", type=int, default=None, help="ddagrab adapter index (old/ddagrab cfg dda_adapter)")
    p.add_argument("--dda-output-idx", type=int, default=None, help="ddagrab output index (cfg dda_output_idx)")
    p.add_argument("--dx-app", default="", help="dx-app.exe path (default: newest rust/target/{debug,release}/dx-app.exe)")
    p.add_argument("--native-exe", default="", help="DroidCapture.exe path override (default tools/native/DroidCapture.exe)")
    p.add_argument("--ffmpeg", default="", help="ffmpeg.exe path override (default tools/ffmpeg/bin/ffmpeg.exe)")
    p.add_argument("--adb", default="", help="adb.exe path (default tools/platform-tools/adb.exe)")
    p.add_argument("--serial", default="", help="adb serial for rust-session logcat (optional)")
    p.add_argument("--monitor-interval", type=float, default=0.5, help="resource sample interval seconds (default 0.5)")
    p.add_argument("--proc-names", default="", help="comma list of process names to sample (default DroidCapture.exe,ffmpeg.exe,dx-app.exe)")
    p.add_argument("--gpu-index", type=int, default=0, help="nvidia-smi GPU index for sampling (default 0)")
    p.add_argument("--nvidia-smi", default="", help="nvidia-smi path override (default: resolved from PATH/System32)")
    p.add_argument("--no-monitor", action="store_true", help="disable CPU/RSS/GPU sampling")
    p.add_argument("--no-gpu-monitor", action="store_true", help="disable GPU sampling only (gpu=null)")
    p.add_argument("--startup-timeout", type=float, default=30.0, help="seconds to wait for the first access unit (default 30)")
    p.add_argument("--no-logcat", action="store_true", help="rust-session: do not start adb logcat")
    p.add_argument("--no-logcat-clear", action="store_true", help="rust-session: do not run adb logcat -c first")
    p.add_argument("--logcat-drain", type=float, default=1.5, help="rust-session: seconds to keep reading logcat after dx-app exits (default 1.5)")
    p.add_argument("--dx-extra", default="", help="extra args appended to the dx-app command line (shell-split)")
    p.add_argument("--slack", type=float, default=1.0, help="extra seconds given to dx-app beyond warmup+duration (default 1.0)")
    p.add_argument("--session-capture", default="native", help="rust-session: --capture backend (native|ddagrab|gdigrab; default native)")
    p.add_argument("--no-session-launch", action="store_false", dest="session_launch", default=True,
                   help="rust-session: do not pass --launch to dx-app session run (default: pass --launch)")
    p.add_argument("--force-stop", action="store_true", help="rust-session: adb shell am force-stop <device-package> before starting dx-app")
    p.add_argument("--wake-after", type=float, default=0.0,
                   help="rust-session: at T+seconds after launch run adb wakeup, dismiss-keyguard, am start (default 0 = off)")
    p.add_argument("--device-package", default="com.droidextend", help="rust-session: phone package for force-stop (default com.droidextend)")
    p.add_argument("--device-component", default="com.droidextend/com.droidextend.MainActivity",
                   help="rust-session: phone component for am start at --wake-after")
    p.add_argument("--session-init", type=float, default=6.0,
                   help="rust-session: extra seconds added to --duration for dx-app init before the first captured frame (default 6.0; run4 init was 5.97 s)")
    p.add_argument("--note", default="", help="free-text note stored in the round settings")


def _settings_from_args(args):
    rect = None
    if args.rect:
        rect = parse_rect(args.rect)
    width = args.width
    height = args.height
    if args.size:
        sw, sh = parse_size(args.size)
        if width is not None and int(width) != sw:
            print("note: --size overrides --width %s -> %s" % (width, sw), file=sys.stderr)
        if height is not None and int(height) != sh:
            print("note: --size overrides --height %s -> %s" % (height, sh), file=sys.stderr)
        width, height = sw, sh
    if width is None:
        width = rect["width"] if rect else DEFAULT_WIDTH
    if height is None:
        height = rect["height"] if rect else DEFAULT_HEIGHT
    proc_names = [x.strip() for x in args.proc_names.split(",") if x.strip()] if args.proc_names else list(DEFAULT_PROC_NAMES)
    dx_extra = shlex.split(args.dx_extra) if args.dx_extra else []
    return RunSettings(
        repo=args.repo, out_dir=args.out, arm=args.arm, round_index=args.round_index,
        tag=args.tag, overwrite=args.overwrite, width=width, height=height, fps=args.fps,
        duration_s=args.duration, warmup_s=args.warmup, rect=rect, encoder=args.encoder,
        codec=args.codec, quality=args.quality, bitrate_mbps=args.bitrate,
        rate_control=args.rate_control, preset=args.preset, gop=args.gop,
        draw_mouse=args.draw_mouse, spatial_aq=args.spatial_aq, adapter=args.adapter,
        output=args.output, dda_adapter=args.dda_adapter, dda_output_idx=args.dda_output_idx,
        dx_app=args.dx_app, native_exe=args.native_exe, adb=args.adb, serial=args.serial,
        ffmpeg=args.ffmpeg, monitor_interval_s=args.monitor_interval, proc_names=proc_names,
        gpu_index=args.gpu_index, nvidia_smi=args.nvidia_smi, monitor=not args.no_monitor,
        gpu_monitor=not args.no_gpu_monitor, startup_timeout_s=args.startup_timeout,
        logcat=not args.no_logcat, logcat_clear=not args.no_logcat_clear,
        logcat_drain_s=args.logcat_drain, dx_extra=dx_extra, slack_s=args.slack,
        session_capture=args.session_capture, notes=args.note,
        session_launch=args.session_launch, force_stop=args.force_stop, wake_after_s=args.wake_after,
        device_package=args.device_package, device_component=args.device_component,
        session_init_s=args.session_init)


def cmd_run(args):
    settings = _settings_from_args(args)
    try:
        doc = runners.run_round(settings)
    except (RunError, FileExistsError) as exc:
        print("error: %s" % exc, file=sys.stderr)
        return 2
    h = doc.get("headline") or {}
    print("round: %s  arm=%s round_index=%s status=%s valid=%s" % (
        Path(doc.get("run_dir", args.out)) / "round.json", doc.get("arm"), doc.get("round_index"),
        doc.get("status"), doc.get("valid")))
    keys = ["capture_frames", "capture_fps_overall", "capture_fps_window_mean", "capture_mbps_mean",
            "fresh_ratio", "repeats_max", "au_gap_p50_ms", "au_gap_p90_ms",
            "enc_ms_p50", "enc_ms_p90", "enc_ms_p99", "enc_ms_max",
            "native_perf_enc_p50_ms_median", "acq_gap_p50_ms", "dropped",
            "capture_keyframes", "startup_ms", "first_frame_ms", "stop_ms",
            "latency_p50_ms", "latency_p90_ms", "latency_max_ms",
            "stamp_minus_enc_done_p50_ms", "enc_start_to_stamp_p50_ms", "stamp_to_send_p50_ms",
            "send_to_release_est_p50_ms", "enc_start_to_release_lower_p50_ms",
            "recv_fps_mean", "shown_fps_mean", "dropped_out", "skipped", "clock_resync_count",
            "gpu_util_mean", "gpu_power_mean_w", "gpu_temp_max_c", "cpu_total_mean_pct",
            "rss_total_mean_mb"]
    parts = []
    for k in keys:
        v = h.get(k)
        if v is None:
            continue
        parts.append("%s=%s" % (k, ("%.4g" % v) if isinstance(v, float) else v))
    if parts:
        print("headline: " + "  ".join(parts))
    if doc.get("errors"):
        print("errors: " + " | ".join(str(e) for e in doc["errors"])[:800])
    warns = doc.get("warnings") or []
    if warns:
        print("warnings (%d): %s" % (len(warns), " | ".join(str(w) for w in warns[:6])[:800]))
    return 0 if doc.get("status") == "ok" else (2 if doc.get("status") == "invalid" else 1)


# --------------------------------------------------------------------------
# compare / aa / report
# --------------------------------------------------------------------------
def _add_compare_args(p, *, aa_only=False):
    p.add_argument("--out", required=True, help="bench directory (round.json discovery) and where compare outputs are written")
    p.add_argument("--rounds", nargs="*", default=None, help="optional explicit round dirs / round.json files / bench dirs (default: --out)")
    if not aa_only:
        p.add_argument("--a", default=None, help="candidate group: arm or arm@tag (default: auto from 2 arms)")
        p.add_argument("--b", default=None, help="baseline group: arm or arm@tag (default: auto from 2 arms)")
        p.add_argument("--paired-by", choices=["auto", "index", "order", "none"], default="auto", help="A/B pairing (default auto: round_index, else sorted order)")
        p.add_argument("--aa-method", choices=["halves", "alternating"], default="halves", help="split used when the comparison is A/A (same arm)")
    else:
        p.add_argument("--arm", default=None, help="arm to split for the A/A noise check (default: the only arm present)")
        p.add_argument("--method", choices=["halves", "alternating"], default="halves", help="halves: round 1..k vs k+1..2k; alternating: odd vs even positions")
    p.add_argument("--metrics", default=None, help="comma list of headline metrics, or 'all' (default: DEFAULT_COMPARE_METRICS present in data)")
    p.add_argument("--all-metrics", action="store_true", help="compare every numeric headline metric present in the data")
    p.add_argument("--stat", choices=["median", "mean"], default="median", help="statistic for diff/CI (default median; compare_groups semantics)")
    p.add_argument("--n-boot", type=int, default=10000, help="bootstrap resamples (default 10000)")
    p.add_argument("--ci", type=float, default=0.95, help="confidence level (default 0.95)")
    p.add_argument("--seed", type=int, default=0, help="bootstrap RNG seed (default 0)")
    p.add_argument("--include-invalid", action="store_true", help="also use rounds whose status is 'invalid' (failed rounds never)")
    p.add_argument("--stem", default=None, help="output file stem (default: compare, or aa for the aa subcommand)")
    p.add_argument("--quiet", action="store_true", help="do not print the summary lines")


def _print_compare(doc):
    s = doc.get("summary") or {}
    print("comparison kind=%s  A=%s rounds=%s  B=%s rounds=%s" % (
        doc.get("kind"), ", ".join((doc.get("a") or {}).get("arms") or []),
        (doc.get("a") or {}).get("round_indices"),
        ", ".join((doc.get("b") or {}).get("arms") or []),
        (doc.get("b") or {}).get("round_indices")))
    print("metrics=%s within_noise=%s beyond_noise=%s insufficient=%s" % (
        s.get("n_metrics"), s.get("n_within_noise"), s.get("n_beyond_noise"), s.get("n_insufficient")))
    if s.get("beyond_noise_metrics"):
        print("beyond noise: " + ", ".join(s["beyond_noise_metrics"]))
    if doc.get("kind") == "aa":
        print("A/A noise OK: %s" % s.get("aa_noise_ok"))
    for w in doc.get("warnings") or []:
        print("warning: " + str(w))


def _run_compare_with_docs(args, docs, stem):
    if not docs:
        print("error: no round.json docs found", file=sys.stderr)
        return 2
    a_spec, b_spec = getattr(args, "a", None), getattr(args, "b", None)
    metrics = args.metrics
    common = dict(metrics=metrics, all_metrics=args.all_metrics, stat=args.stat,
                  n_boot=args.n_boot, ci=args.ci, seed=args.seed,
                  include_invalid=args.include_invalid)
    if a_spec or b_spec:
        if not (a_spec and b_spec):
            print("error: --a and --b must be given together", file=sys.stderr)
            return 2
        arm_a, tag_a = compare_mod.parse_arm_spec(a_spec)
        arm_b, tag_b = compare_mod.parse_arm_spec(b_spec)
        a_docs = compare_mod.filter_docs(docs, arm=arm_a, tag=tag_a, include_invalid=args.include_invalid)
        b_docs = compare_mod.filter_docs(docs, arm=arm_b, tag=tag_b, include_invalid=args.include_invalid)
        if arm_a == arm_b and tag_a == tag_b:
            doc = compare_mod.compare_aa_docs(a_docs, method=args.aa_method, **common)
        else:
            doc = compare_mod.compare_docs(a_docs, b_docs, label_a=a_spec, label_b=b_spec, kind="ab",
                                           paired_by=args.paired_by, **common)
    else:
        usable = [d for d in docs if compare_mod.is_usable(d, args.include_invalid)]
        arms = sorted({str(d.get("arm")) for d in usable})
        if len(arms) == 1:
            doc = compare_mod.compare_aa_docs(usable, arm=arms[0], method=args.aa_method, **common)
        elif len(arms) == 2:
            ranked = sorted(arms, key=compare_mod.candidate_rank)
            new_arm, old_arm = ranked[0], ranked[1]
            if compare_mod.candidate_rank(new_arm) == compare_mod.candidate_rank(old_arm):
                print("error: cannot infer A/B roles for arms %s; pass --a and --b" % arms, file=sys.stderr)
                return 2
            doc = compare_mod.compare_docs([d for d in usable if d.get("arm") == new_arm],
                                           [d for d in usable if d.get("arm") == old_arm],
                                           label_a="%s (new)" % new_arm, label_b="%s (old)" % old_arm,
                                           kind="ab", paired_by=args.paired_by, **common)
        else:
            print("error: %d usable arms present (%s); pass --a and --b (e.g. --a rust-native --b old-native)" % (len(arms), ", ".join(arms)), file=sys.stderr)
            return 2
    jpath, mpath = compare_mod.write_compare(doc, args.out, stem=stem)
    if not args.quiet:
        _print_compare(doc)
        print("wrote: %s" % jpath)
        print("wrote: %s" % mpath)
    return 0


def cmd_compare(args):
    docs = compare_mod.load_round_docs(args.rounds if args.rounds else [args.out])
    return _run_compare_with_docs(args, docs, args.stem or "compare")


def cmd_aa(args):
    docs = compare_mod.load_round_docs(args.rounds if args.rounds else [args.out])
    if not docs:
        print("error: no round.json docs found", file=sys.stderr)
        return 2
    docs = compare_mod.filter_docs(docs, arm=args.arm, include_invalid=args.include_invalid)
    if not docs:
        print("error: no usable rounds for arm %r" % (args.arm,), file=sys.stderr)
        return 2
    try:
        doc = compare_mod.compare_aa_docs(docs, arm=args.arm, method=args.method,
                                          metrics=args.metrics, all_metrics=args.all_metrics,
                                          stat=args.stat, n_boot=args.n_boot, ci=args.ci,
                                          seed=args.seed, include_invalid=args.include_invalid)
    except ValueError as exc:
        print("error: %s" % exc, file=sys.stderr)
        return 2
    jpath, mpath = compare_mod.write_compare(doc, args.out, stem=args.stem or "aa")
    if not args.quiet:
        _print_compare(doc)
        print("wrote: %s" % jpath)
        print("wrote: %s" % mpath)
    return 0


def _parse_pairs(pair_args):
    if not pair_args:
        return None
    out = []
    for spec in pair_args:
        if "=" in spec:
            new, old = spec.split("=", 1)
        elif ":" in spec:
            new, old = spec.split(":", 1)
        else:
            raise ValueError("--pair must look like NEW=OLD (got %r)" % spec)
        out.append((new.strip(), old.strip()))
    return out


def cmd_report(args):
    try:
        pairs = _parse_pairs(args.pair)
    except ValueError as exc:
        print("error: %s" % exc, file=sys.stderr)
        return 2
    docs = compare_mod.load_round_docs([args.out])
    rep = report_mod.build_report(args.out, docs=docs, metrics=args.metrics,
                                  all_metrics=args.all_metrics, include_invalid=args.include_invalid,
                                  stat=args.stat, n_boot=args.n_boot, ci=args.ci, seed=args.seed,
                                  pairs=pairs, aa=args.aa)
    jpath, mpath = report_mod.write_report(args.out, rep)
    print("report: rounds=%s usable=%s arms=%s comparisons=%s aa=%s" % (
        rep.get("n_docs"), rep.get("n_usable"), ", ".join(rep.get("arms", {}).keys()),
        len(rep.get("comparisons") or []), len(rep.get("aa") or [])))
    for c in rep.get("comparisons") or []:
        s = c.get("summary") or {}
        print("  %s: within_noise=%s beyond_noise=%s insufficient=%s" % (
            c.get("name"), s.get("n_within_noise"), s.get("n_beyond_noise"), s.get("n_insufficient")))
    print("wrote: %s" % jpath)
    print("wrote: %s" % mpath)
    return 0


# --------------------------------------------------------------------------
# parser / main
# --------------------------------------------------------------------------
def build_parser():
    parser = argparse.ArgumentParser(
        prog="stage5.py",
        description="DroidExtend Stage-5 bench: env / run / compare / aa / report (stdlib only).",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog="See the module docstring (top of this file) for arms, examples and clock notes.")
    parser.add_argument("--version", action="version", version="stage5 " + TOOL_VERSION)
    sub = parser.add_subparsers(dest="command", metavar="COMMAND")

    pe = sub.add_parser("env", help="write environment.json (tools hashes, git, GPU, display, Python)",
                        description="Collect a read-only environment snapshot. Never starts admin_service and never runs adb.")
    pe.add_argument("--repo", default=".", help="repo root (default .)")
    pe.add_argument("--out", required=True, help="output directory; writes <out>/environment.json")
    pe.add_argument("--no-admin", action="store_true", help="do not probe admin_service (default behaviour; kept for CLI compatibility)")
    pe.add_argument("--admin-port", type=int, default=None, help="optional: ping an already-running admin_service on this port (read-only ping; not started by this tool)")
    pe.set_defaults(func=cmd_env)

    pr = sub.add_parser("run", help="run one bench round for an arm and write round.json + raw artifacts",
                        description="Run one round. Old arms drive host/capture.py Capture in-process (no GUI); native-direct runs DroidCapture.exe --verbose; rust arms call dx-app media capture / session run. Round dir: <out>/<arm>-rNN[-tag].")
    pr.add_argument("--arm", required=True, choices=list(runners.ALL_ARMS), help="arm to run (old-session is exploratory/not implemented)")
    _add_common_run_args(pr)
    pr.set_defaults(func=cmd_run)

    pc = sub.add_parser("compare", help="A/B or A/A comparison over round.json docs (bootstrap CI, Wilcoxon, HL, MDE)",
                        description="Compare two groups of rounds (A = candidate/new, B = baseline/old; diff = A - B). With two arms present the candidate is auto-chosen by technology (rust-*, native-direct before old-*); with one arm it does an A/A split. Writes <out>/<stem>.json + <stem>.md.")
    _add_compare_args(pc)
    pc.set_defaults(func=cmd_compare)

    pa = sub.add_parser("aa", help="A/A noise check: split one arm's rounds into two groups and compare",
                        description="Split one arm's valid rounds into halves (or alternating positions) and run the same statistics as compare. Expected: every metric within noise (MDE = max(2*SD, floor)). Writes <out>/<stem>.json + <stem>.md.")
    _add_compare_args(pa, aa_only=True)
    pa.set_defaults(func=cmd_aa, stem="aa")

    prep = sub.add_parser("report", help="aggregate a bench dir into report.md + report.json",
                          description="Aggregate every round.json under --out: round status table, default A/B pairs (rust-* vs old-*), per-arm aggregates, limitations. Writes report.json + report.md into --out.")
    prep.add_argument("--out", required=True, help="bench output directory containing */round.json")
    prep.add_argument("--include-invalid", action="store_true", help="also use 'invalid' rounds in statistics (failed never)")
    prep.add_argument("--metrics", default=None, help="comma list of headline metrics, or 'all'")
    prep.add_argument("--all-metrics", action="store_true", help="compare every numeric headline metric")
    prep.add_argument("--stat", choices=["median", "mean"], default="median", help="statistic for diff/CI (default median)")
    prep.add_argument("--n-boot", type=int, default=10000, help="bootstrap resamples (default 10000)")
    prep.add_argument("--ci", type=float, default=0.95, help="confidence level (default 0.95)")
    prep.add_argument("--seed", type=int, default=0, help="bootstrap RNG seed (default 0)")
    prep.add_argument("--pair", action="append", default=None, help="custom A/B pair NEW=OLD (repeatable); default: rust-native/old-native, rust-ddagrab/old-ddagrab, rust-gdigrab/old-gdigrab, rust-native/native-direct, rust-session/old-session")
    prep.add_argument("--aa", action="store_true", help="also run A/A splits for every arm with >=2 valid rounds")
    prep.set_defaults(func=cmd_report)
    return parser


def main(argv=None):
    parser = build_parser()
    args = parser.parse_args(argv)
    if not getattr(args, "command", None):
        parser.print_help()
        return 2
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
