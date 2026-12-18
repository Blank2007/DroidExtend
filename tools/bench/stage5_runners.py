"""Stage-5 bench runners: old Capture arms, native-direct, Rust media/session.

Every runner writes raw artifacts into its round directory and returns a result
dict.  finalize_round turns that into metrics + headline + round.json.
Only the standard library is used; host/ sources are imported read-only and
subclassed in memory for stderr capture (never modified on disk).
"""
from __future__ import annotations

import ctypes
import importlib.util
import json
import os
import platform
import shutil
import subprocess
import sys
import threading
import time
import traceback
from dataclasses import dataclass, field, fields
from datetime import datetime
from pathlib import Path

import stats
import stage5_trace as trace
from stage5_metrics import build_headline, build_metrics, evaluate_validity
from stage5_monitor import (DEFAULT_PROC_NAMES, ResourceMonitor, resolve_nvidia_smi,
                            summarize_monitor)
from stage5_util import (SCHEMA_ROUND, TOOL_VERSION, EXTRACTION_REVISION, canonical_json, config_hash,
                         dedupe_keep_order, ensure_dir, now_us, parse_rect,
                         sha256_file, utc_now_iso, write_json)

CREATE_NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0x08000000)

OLD_ARMS = {"old-native": "native", "old-ddagrab": "ddagrab", "old-gdigrab": "gdigrab"}
RUST_MEDIA_ARMS = {"rust-native": "native", "rust-ddagrab": "ddagrab", "rust-gdigrab": "gdigrab"}
SESSION_ARMS = ("rust-session", "old-session")
SUPPORTED_ARMS = tuple(OLD_ARMS) + ("native-direct",) + tuple(RUST_MEDIA_ARMS) + SESSION_ARMS
ALL_ARMS = tuple(OLD_ARMS) + ("native-direct",) + tuple(RUST_MEDIA_ARMS) + SESSION_ARMS


class RunError(RuntimeError):
    """A bench-run configuration or environment problem (round not usable)."""


# --------------------------------------------------------------------------
# settings
# --------------------------------------------------------------------------
@dataclass
class RunSettings:
    repo: str = "."
    out_dir: str = "tools/tmp/stage5-bench"
    arm: str = "native-direct"
    round_index: int = 1
    tag: str = ""
    overwrite: bool = False
    width: int = 2560
    height: int = 1600
    fps: int = 120
    duration_s: float = 20.0
    warmup_s: float = 5.0
    rect: object = None            # dict or "X,Y,W,H"; default 0,0,width,height
    encoder: str = ""
    codec: str = "h264"
    quality: int = 20
    bitrate_mbps: float = 20.0
    rate_control: str = "vbr"
    preset: str = "p1"
    gop: object = None
    draw_mouse: bool = False
    spatial_aq: bool = False
    adapter: object = None
    output: object = None
    dda_adapter: object = None
    dda_output_idx: object = None
    dx_app: str = ""
    native_exe: str = ""
    adb: str = ""
    serial: str = ""
    ffmpeg: str = ""
    monitor_interval_s: float = 0.5
    proc_names: object = field(default_factory=lambda: list(DEFAULT_PROC_NAMES))
    gpu_index: int = 0
    nvidia_smi: str = ""
    monitor: bool = True
    gpu_monitor: bool = True
    startup_timeout_s: float = 30.0
    logcat: bool = True
    logcat_clear: bool = True
    logcat_drain_s: float = 1.5
    dx_extra: list = field(default_factory=list)
    slack_s: float = 1.0
    session_capture: str = "native"
    session_launch: bool = True
    force_stop: bool = False
    wake_after_s: float = 0.0
    device_package: str = "com.droidextend"
    device_component: str = "com.droidextend/com.droidextend.MainActivity"
    session_init_s: float = 6.0
    notes: str = ""

    def rect_dict(self):
        if isinstance(self.rect, dict):
            return {k: int(self.rect[k]) for k in ("left", "top", "width", "height")}
        if isinstance(self.rect, str) and self.rect.strip():
            return parse_rect(self.rect)
        return parse_rect("0,0,%d,%d" % (int(self.width), int(self.height)))

    def encoder_name(self):
        if self.encoder:
            return str(self.encoder)
        return "hevc_nvenc" if str(self.codec).lower() == "hevc" else "h264_nvenc"

    def total_duration_s(self):
        return float(self.warmup_s) + float(self.duration_s) + max(0.0, float(self.slack_s))

    def config_dict(self):
        keys = ("arm", "width", "height", "fps", "duration_s", "warmup_s", "encoder",
                "codec", "quality", "bitrate_mbps", "rate_control", "preset", "gop",
                "draw_mouse", "spatial_aq", "adapter", "output", "dda_adapter",
                "dda_output_idx", "session_capture", "slack_s", "logcat",
                "logcat_clear", "monitor_interval_s", "gpu_index",
                "session_launch", "force_stop", "wake_after_s", "device_package",
                "device_component", "session_init_s")
        out = {k: getattr(self, k) for k in keys}
        out["rect"] = self.rect_dict()
        out["encoder_effective"] = self.encoder_name()
        return out

    def to_dict(self):
        out = {}
        for f in fields(self):
            out[f.name] = getattr(self, f.name)
        out["rect"] = self.rect_dict() if self.rect is not None else None
        out["proc_names"] = list(self.proc_names or [])
        out["dx_extra"] = list(self.dx_extra or [])
        return out


def normalize_settings(s):
    """Coerce CLI-ish values (comma strings, bools) into RunSettings types."""
    if isinstance(s.proc_names, str):
        s.proc_names = [x.strip() for x in s.proc_names.split(",") if x.strip()]
    if s.rect is not None and not isinstance(s.rect, dict):
        s.rect = parse_rect(str(s.rect))
    if s.dx_extra is None:
        s.dx_extra = []
    if isinstance(s.dx_extra, str):
        s.dx_extra = s.dx_extra.split()
    s.width = int(s.width)
    s.height = int(s.height)
    s.fps = int(s.fps)
    s.round_index = int(s.round_index)
    s.quality = int(s.quality)
    s.duration_s = float(s.duration_s)
    s.warmup_s = float(s.warmup_s)
    s.slack_s = float(s.slack_s)
    s.bitrate_mbps = float(s.bitrate_mbps)
    s.monitor_interval_s = float(s.monitor_interval_s)
    s.startup_timeout_s = float(s.startup_timeout_s)
    s.logcat_drain_s = float(s.logcat_drain_s)
    s.session_init_s = float(s.session_init_s)
    if s.duration_s <= 0:
        raise RunError("--duration must be > 0")
    if s.warmup_s < 0:
        raise RunError("--warmup must be >= 0")
    if s.fps < 1 or s.width < 2 or s.height < 2:
        raise RunError("invalid --fps/--width/--height")
    if s.rate_control not in ("vbr", "cbr"):
        raise RunError("--rate-control must be vbr or cbr")
    if s.round_index < 1:
        raise RunError("--round-index must be >= 1")
    if s.tag and not _TAG_RE.match(str(s.tag)):
        raise RunError("--tag may only contain letters, digits, '-', '_' and '.'")
    if s.arm not in ALL_ARMS:
        raise RunError("unknown arm %r (expected one of: %s)" % (s.arm, ", ".join(ALL_ARMS)))
    return s


_TAG_RE = __import__("re").compile(r"^[A-Za-z0-9_.-]+$")


# --------------------------------------------------------------------------
# path resolution / environment
# --------------------------------------------------------------------------
_HASH_CACHE = {}


def _file_record(path):
    if not path:
        return None
    p = Path(path)
    try:
        st = p.stat()
    except OSError:
        return {"path": str(p), "exists": False}
    if not p.is_file():
        return {"path": str(p), "exists": False}
    key = (str(p.resolve()), st.st_size, st.st_mtime_ns)
    if key not in _HASH_CACHE:
        try:
            _HASH_CACHE[key] = sha256_file(p)
        except OSError:
            _HASH_CACHE[key] = None
    return {"path": str(p), "exists": True, "size": st.st_size,
            "mtime": datetime.fromtimestamp(st.st_mtime).astimezone().isoformat(timespec="seconds"),
            "sha256": _HASH_CACHE[key]}


def _git_info(repo):
    repo = Path(repo)
    exe = shutil.which("git")
    if not exe:
        for cand in (r"C:\Program Files\Git\cmd\git.exe", r"C:\Program Files\Git\bin\git.exe",
                     r"C:\Program Files (x86)\Git\cmd\git.exe"):
            if os.path.isfile(cand):
                exe = cand
                break

    def run(args):
        if not exe:
            return None
        try:
            r = subprocess.run([exe, "-C", str(repo)] + args, capture_output=True, text=True,
                               timeout=15, creationflags=CREATE_NO_WINDOW)
            return r.stdout.strip() if r.returncode == 0 else None
        except Exception:
            return None

    st = run(["status", "--porcelain"])
    if st is not None:
        return {"head": run(["rev-parse", "HEAD"]), "branch": run(["rev-parse", "--abbrev-ref", "HEAD"]),
                "dirty": bool(st), "porcelain": st.splitlines()[:20], "source": "git-cli"}
    # Fallback: read .git metadata directly (git.exe is not installed on this machine).
    try:
        gd = repo / ".git"
        if gd.is_file():
            txt = gd.read_text(encoding="utf-8", errors="replace").strip()
            if txt.lower().startswith("gitdir:"):
                gd = (repo / txt.split(":", 1)[1].strip()).resolve()
        if not gd.is_dir():
            return {"head": None, "branch": None, "dirty": None, "porcelain": [], "source": "none",
                    "note": "git executable not found and no .git directory"}
        head_txt = (gd / "HEAD").read_text(encoding="utf-8", errors="replace").strip()
        branch = None
        sha = None
        if head_txt.startswith("ref:"):
            ref = head_txt.split(":", 1)[1].strip()
            branch = ref[len("refs/heads/"):] if ref.startswith("refs/heads/") else ref
            loose = gd / ref.replace("/", os.sep)
            if loose.is_file():
                sha = loose.read_text(encoding="utf-8", errors="replace").strip()
            elif (gd / "packed-refs").is_file():
                for line in (gd / "packed-refs").read_text(encoding="utf-8", errors="replace").splitlines():
                    if not line or line.startswith("#") or line.startswith("^"):
                        continue
                    parts = line.split()
                    if len(parts) == 2 and parts[1] == ref:
                        sha = parts[0]
                        break
        elif len(head_txt) == 40:
            sha = head_txt
        return {"head": sha, "branch": branch, "dirty": None, "porcelain": [], "source": "dot-git",
                "note": "git executable not found on PATH; HEAD/branch read from .git metadata; dirty state unknown"}
    except Exception as exc:
        return {"head": None, "branch": None, "dirty": None, "porcelain": [], "source": "error",
                "note": "%s: %s" % (type(exc).__name__, exc)}


def display_layout():
    """Read-only monitor layout via Win32 EnumDisplayMonitors (never changes it)."""
    try:
        from ctypes import wintypes

        class RECT(ctypes.Structure):
            _fields_ = [("left", ctypes.c_long), ("top", ctypes.c_long),
                        ("right", ctypes.c_long), ("bottom", ctypes.c_long)]

        class MONITORINFOEXW(ctypes.Structure):
            _fields_ = [("cbSize", wintypes.DWORD), ("rcMonitor", RECT), ("rcWork", RECT),
                        ("dwFlags", wintypes.DWORD), ("szDevice", ctypes.c_wchar * 32)]

        class DEVMODEW(ctypes.Structure):
            _fields_ = [
                ("dmDeviceName", ctypes.c_wchar * 32), ("dmSpecVersion", wintypes.WORD),
                ("dmDriverVersion", wintypes.WORD), ("dmSize", wintypes.WORD),
                ("dmDriverExtra", wintypes.WORD), ("dmFields", wintypes.DWORD),
                ("dmPositionX", ctypes.c_long), ("dmPositionY", ctypes.c_long),
                ("dmDisplayOrientation", wintypes.DWORD), ("dmDisplayFixedOutput", wintypes.DWORD),
                ("dmColor", ctypes.c_short), ("dmDuplex", ctypes.c_short),
                ("dmYResolution", ctypes.c_short), ("dmTTOption", ctypes.c_short),
                ("dmCollate", ctypes.c_short), ("dmFormName", ctypes.c_wchar * 32),
                ("dmLogPixels", wintypes.WORD), ("dmBitsPerPel", wintypes.DWORD),
                ("dmPelsWidth", wintypes.DWORD), ("dmPelsHeight", wintypes.DWORD),
                ("dmDisplayFlags", wintypes.DWORD), ("dmDisplayFrequency", wintypes.DWORD),
                ("dmICMMethod", wintypes.DWORD), ("dmICMIntent", wintypes.DWORD),
                ("dmMediaType", wintypes.DWORD), ("dmDitherType", wintypes.DWORD),
                ("dmReserved1", wintypes.DWORD), ("dmReserved2", wintypes.DWORD),
                ("dmPanningWidth", wintypes.DWORD), ("dmPanningHeight", wintypes.DWORD),
            ]

        user32 = ctypes.windll.user32
        out = []

        def cb(hmon, hdc, lprc, lparam):
            mi = MONITORINFOEXW()
            mi.cbSize = ctypes.sizeof(MONITORINFOEXW)
            if user32.GetMonitorInfoW(hmon, ctypes.byref(mi)):
                rec = {
                    "device": mi.szDevice,
                    "left": mi.rcMonitor.left, "top": mi.rcMonitor.top,
                    "right": mi.rcMonitor.right, "bottom": mi.rcMonitor.bottom,
                    "width": mi.rcMonitor.right - mi.rcMonitor.left,
                    "height": mi.rcMonitor.bottom - mi.rcMonitor.top,
                    "primary": bool(mi.dwFlags & 1),
                    "work": [mi.rcWork.left, mi.rcWork.top, mi.rcWork.right, mi.rcWork.bottom],
                }
                try:
                    # Read-only: current physical mode of this monitor (DPI-unaware process
                    # coordinates are virtualised, so record the real mode as well).
                    dm = DEVMODEW()
                    dm.dmSize = ctypes.sizeof(DEVMODEW)
                    if user32.EnumDisplaySettingsW(mi.szDevice, 0xFFFFFFFF, ctypes.byref(dm)):
                        rec["physical_width"] = int(dm.dmPelsWidth)
                        rec["physical_height"] = int(dm.dmPelsHeight)
                        rec["bpp"] = int(dm.dmBitsPerPel)
                        rec["frequency_hz"] = int(dm.dmDisplayFrequency)
                except Exception as exc:
                    rec["mode_error"] = "%s: %s" % (type(exc).__name__, exc)
                out.append(rec)
            return 1

        proc = ctypes.WINFUNCTYPE(ctypes.c_int, wintypes.HMONITOR, wintypes.HDC,
                                  ctypes.POINTER(RECT), wintypes.LPARAM)(cb)
        user32.EnumDisplayMonitors(0, 0, proc, 0)
        return out
    except Exception as exc:
        return {"error": "%s: %s" % (type(exc).__name__, exc)}


def collect_environment(repo, files=None, gpu=None, display=False):
    """Environment subset recorded per round (and by the env subcommand)."""
    repo = Path(repo)
    doc = {
        "captured_at": utc_now_iso(),
        "python": {"version": platform.python_version(),
                   "implementation": platform.python_implementation(),
                   "executable": sys.executable},
        "platform": platform.platform(),
        "repo": str(repo),
        "git": _git_info(repo) if repo.exists() else None,
        "files": {k: _file_record(v) for k, v in (files or {}).items()},
        "gpu": gpu,
        "nvidia_smi": str(resolve_nvidia_smi() or "") or None,
    }
    if display:
        doc["display"] = display_layout()
    return doc


def _which_or_path(value):
    if not value:
        return None
    p = Path(value)
    if p.is_file():
        return p
    w = shutil.which(str(value))
    return Path(w) if w else None


def resolve_dx_app(settings):
    if settings.dx_app:
        p = _which_or_path(settings.dx_app)
        if p is None:
            raise RunError("dx-app not found: %s" % settings.dx_app)
        return p
    repo = Path(settings.repo).resolve()
    cands = [repo / "rust" / "target" / "debug" / "dx-app.exe",
             repo / "rust" / "target" / "release" / "dx-app.exe"]
    existing = [p for p in cands if p.is_file()]
    if not existing:
        raise RunError("dx-app.exe not built (looked in rust/target/debug and rust/target/release);"
                       " pass --dx-app or wait for the lead's build")
    return max(existing, key=lambda p: p.stat().st_mtime)


def resolve_native_exe(settings, repo):
    if settings.native_exe:
        p = Path(settings.native_exe)
        if not p.is_file():
            raise RunError("native exe not found: %s" % settings.native_exe)
        return p
    return Path(repo) / "tools" / "native" / "DroidCapture.exe"


def resolve_ffmpeg_exe(settings, repo):
    if settings.ffmpeg:
        return Path(settings.ffmpeg)
    return Path(repo) / "tools" / "ffmpeg" / "bin" / "ffmpeg.exe"


def resolve_adb_exe(settings, repo):
    if settings.adb:
        p = _which_or_path(settings.adb)
        return p or Path(settings.adb)
    return Path(repo) / "tools" / "platform-tools" / "adb.exe"


def _adb_shell(adb, serial, *shell_args, timeout=20.0):
    """Run one short `adb shell ...` command and return its result dict."""
    cmd = [str(adb)]
    if serial:
        cmd += ["-s", str(serial)]
    cmd += ["shell"] + [str(x) for x in shell_args]
    t0 = now_us()
    try:
        r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace",
                           timeout=float(timeout), creationflags=CREATE_NO_WINDOW)
        return {"argv": cmd, "returncode": r.returncode, "ok": r.returncode == 0,
                "stdout": (r.stdout or "").strip()[-2000:], "stderr": (r.stderr or "").strip()[-1000:],
                "ms": round((now_us() - t0) / 1000.0, 1)}
    except Exception as exc:
        return {"argv": cmd, "returncode": None, "ok": False, "error": "%s: %s" % (type(exc).__name__, exc),
                "ms": round((now_us() - t0) / 1000.0, 1)}


def _device_wake_worker(settings, adb, t_launch, sink):
    """After wake_after_s seconds: wake the device, dismiss keyguard, start the app."""
    try:
        target = t_launch + int(float(settings.wake_after_s) * 1e6)
        remain = (target - now_us()) / 1e6
        if remain > 0:
            time.sleep(remain)
        steps = [("wakeup", ["input", "keyevent", "KEYCODE_WAKEUP"]),
                 ("dismiss_keyguard", ["wm", "dismiss-keyguard"]),
                 ("start_activity", ["am", "start", "-n", settings.device_component])]
        for role, sargs in steps:
            act = _adb_shell(adb, settings.serial, *sargs)
            act["role"] = role
            act["t_rel_ms"] = round((now_us() - t_launch) / 1000.0, 1)
            sink.append(act)
    except Exception as exc:
        sink.append({"role": "wake_worker", "ok": False, "error": "%s: %s" % (type(exc).__name__, exc)})


# --------------------------------------------------------------------------
# monitor helpers
# --------------------------------------------------------------------------
def make_monitor(settings):
    if not settings.monitor:
        return None
    nvsmi = settings.nvidia_smi or resolve_nvidia_smi()
    return ResourceMonitor(interval_s=settings.monitor_interval_s,
                           proc_names=list(settings.proc_names or []),
                           # Count the bench/host process as "host" so all_pct /
                           # rss_all include the host implementation. Without this
                           # old-session (old host in-process) and rust-session
                           # (dx-app subprocess) count different processes and CPU/RSS
                           # are not comparable.
                           host_pid=os.getpid(),
                           nvidia_smi=nvsmi, gpu_index=settings.gpu_index,
                           enabled=True, gpu_enabled=bool(settings.gpu_monitor and nvsmi))


def _stop_monitor(mon):
    if mon is None:
        return []
    try:
        return mon.stop()
    except Exception:
        return list(getattr(mon, "samples", []) or [])


def _resource_summary(samples, mon, mon0, mon1):
    summary = summarize_monitor(samples, mon0, mon1)
    if mon is not None:
        summary["gpu_error"] = getattr(mon, "gpu_error", None) or summary.get("gpu_error")
        summary["monitor_error"] = getattr(mon, "error", None)
    return summary


# --------------------------------------------------------------------------
# old Python Capture (in-memory subclass, read-only import)
# --------------------------------------------------------------------------
_OLD_CAPTURE_CACHE = {}


def load_old_capture(repo):
    """Import host/capture.py read-only under a private module name."""
    repo = Path(repo).resolve()
    key = str(repo)
    if key in _OLD_CAPTURE_CACHE:
        return _OLD_CAPTURE_CACHE[key]
    for p in (str(repo), str(repo / "host")):
        if p not in sys.path:
            sys.path.insert(0, p)
    path = repo / "host" / "capture.py"
    if not path.is_file():
        raise RunError("host/capture.py not found under %s" % repo)
    name = "stage5_host_capture"
    if name in sys.modules:
        hc = sys.modules[name]
        _OLD_CAPTURE_CACHE[key] = hc
        return hc
    spec = importlib.util.spec_from_file_location(name, path)
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod
    spec.loader.exec_module(mod)
    _OLD_CAPTURE_CACHE[key] = mod
    return mod


_RECORDING_CLASS_CACHE = {}


def recording_capture_class(hc):
    """Capture subclass that keeps every stderr line with a receipt time."""
    key = id(hc)
    if key in _RECORDING_CLASS_CACHE:
        return _RECORDING_CLASS_CACHE[key]

    class RecordingCapture(hc.Capture):
        def __init__(self, cfg, rect, log=None):
            super().__init__(cfg, rect, log)
            self.stderr_lines = []
            self.stderr_nbytes = 0
            self.stderr_thread_done = False
            self._stderr_partial = ""

        def _drain_err(self, p):
            try:
                while True:
                    chunk = p.stderr.read1(4096)
                    if not chunk:
                        break
                    t = now_us()
                    text = chunk.decode("utf-8", "replace")
                    self.err_tail = (self.err_tail + text)[-4000:]
                    self.stderr_nbytes += len(chunk)
                    self._stderr_partial += text
                    while "\n" in self._stderr_partial:
                        line, self._stderr_partial = self._stderr_partial.split("\n", 1)
                        self.stderr_lines.append({"t_recv_us": t, "line": line.rstrip("\r")})
            except Exception:
                pass
            finally:
                try:
                    if self._stderr_partial:
                        self.stderr_lines.append({"t_recv_us": now_us(),
                                                  "line": self._stderr_partial.rstrip("\r")})
                        self._stderr_partial = ""
                finally:
                    self.stderr_thread_done = True

    _RECORDING_CLASS_CACHE[key] = RecordingCapture
    return RecordingCapture


def old_capture_cfg(settings, backend):
    cfg = {
        "backend": backend,
        "encoder": settings.encoder_name(),
        "fps": int(settings.fps),
        "bitrate_mbps": float(settings.bitrate_mbps),
        "quality": int(settings.quality),
        "rate_control": settings.rate_control,
        "preset": settings.preset,
        "gop": int(settings.gop) if settings.gop is not None else 0,
        "draw_mouse": bool(settings.draw_mouse),
        "spatial_aq": bool(settings.spatial_aq),
    }
    if backend == "ddagrab":
        if settings.dda_adapter is not None:
            cfg["dda_adapter"] = int(settings.dda_adapter)
        if settings.dda_output_idx is not None:
            cfg["dda_output_idx"] = int(settings.dda_output_idx)
    return cfg


def _apply_native_override(cap, settings):
    """Force the native adapter/output pair when both were given."""
    if settings.adapter is not None and settings.output is not None:
        cap.dda_adapter = int(settings.adapter)
        cap.dda_output = int(settings.output)
        return True
    return False


def _new_result(settings):
    return {"status": "ok", "arm": settings.arm, "records": [], "native_perf": [],
            "phone_perf": [], "phone_events": [], "dxu1": [], "trace_events": [],
            "commands": [], "timing": {}, "window": None, "capture_meta": {},
            "artifacts": {}, "warnings": [], "notes": [], "errors": [],
            "stderr_tail": "", "summary": None, "backend": None, "files": {},
            "clock_map": None, "resources": None}


def _write_lines(path, records, key="line"):
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        for rec in records:
            fh.write(str(rec.get(key, "")) + "\n")


def _write_jsonl(path, rows):
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        for row in rows:
            fh.write(json.dumps(row, ensure_ascii=False) + "\n")


_TRACE_RECORD_FIELDS = ("t_boundary_us", "t_poll_us", "native_t_out_us", "native_t_out_raw_us",
                        "native_frame", "t_enc_done_est_us", "t_enc_start_est_us")


def _synth_old_trace(records, native_perf, backend, extra=None, clock="host_monotonic_us"):
    events = [{"v": 1, "kind": "backend_start", "backend": backend, "attempt": 1, "ok": True}]
    for r in records:
        ev = {"v": 1, "kind": "capture", "seq": r.get("seq"), "backend": backend,
              "keyframe": bool(r.get("key")), "bytes": r.get("bytes"),
              "t_stamp_us": r.get("t_stamp_us"), "t_recv_us": r.get("t_recv_us"),
              "fresh": r.get("fresh"), "enc_ms": r.get("enc_ms"),
              "synthetic": True, "clock": clock}
        for k in _TRACE_RECORD_FIELDS:
            if r.get(k) is not None:
                ev[k] = r[k]
        events.append(ev)
    for p in native_perf:
        q = {k: v for k, v in p.items() if k != "raw"}
        events.append({"v": 1, "kind": "native_perf", "t_recv_us": p.get("t_recv_us"),
                       "t_us": p.get("t_recv_us"), "perf": q, "synthetic": True})
    events.append({"v": 1, "kind": "backend_stop", "backend": backend, "synthetic": True,
                   "extra": extra or {}})
    return events


# --------------------------------------------------------------------------
# old arms (old-native / old-ddagrab / old-gdigrab)
# --------------------------------------------------------------------------
def run_old_arm(settings, run_dir):
    repo = Path(settings.repo).resolve()
    hc = load_old_capture(repo)
    Rec = recording_capture_class(hc)
    backend = OLD_ARMS[settings.arm]
    rect = settings.rect_dict()
    cfg = old_capture_cfg(settings, backend)
    res = _new_result(settings)
    log_entries = []

    def log(msg):
        log_entries.append({"t_us": now_us(), "line": str(msg)})

    res["files"] = {"native": str(resolve_native_exe(settings, repo)),
                    "ffmpeg": str(resolve_ffmpeg_exe(settings, repo))}
    res["commands"].append({"role": "old-capture", "argv": ["<in-process>", "host/capture.py", "Capture.start"], "backend": backend, "cfg": cfg, "rect": rect, "cwd": str(repo)})
    res["capture_meta"] = {"runner": "old-python-Capture", "cfg": cfg, "rect": rect,
                           "fps_target": int(settings.fps),
                           "fresh_note": "old Capture does not expose per-AU fresh/enc; per-frame fields are None. Use native perf windows and the native-direct arm for fresh_ratio.",
                           "arrival_clock": "host clock.now_us (time.monotonic us); stamps are shared per read() chunk"}
    if settings.adapter is not None or settings.output is not None:
        res["notes"].append("--adapter/--output only apply to native-direct and rust arms; old arms use Capture's own selection")

    cap = Rec(cfg, rect, log=log)
    if backend == "native":
        _apply_native_override(cap, settings)

    def take(units, poll_us):
        recs = res["records"]
        for u in units:
            data, key, st = u
            recs.append({"seq": len(recs), "key": bool(key), "bytes": len(data),
                         "t_stamp_us": int(st), "t_recv_us": int(st), "t_boundary_us": int(st),
                         "t_poll_us": int(poll_us), "fresh": None, "enc_ms": None,
                         "backend": backend})

    mon = make_monitor(settings)
    if mon is not None:
        mon.start()
    t_launch = now_us()
    started = False
    used_backend = None
    t_start_return = None
    t_stop_call = None
    t_exit = None
    t_stop_done = None
    proc_exit = None
    early_exit = False
    samples = []
    host_now = getattr(hc, "now_us", None) or now_us
    try:
        try:
            used_backend = cap.start()
            t_start_return = now_us()
            started = True
        except Exception as exc:
            res["status"] = "failed"
            res["errors"].append("Capture.start failed: %s: %s" % (type(exc).__name__, exc))
            res["stderr_tail"] = cap.err_tail
        if started:
            warmup_us = int(round(float(settings.warmup_s) * 1e6))
            dur_us = int(round(float(settings.duration_s) * 1e6))
            deadline = now_us() + int(float(settings.startup_timeout_s) * 1e6)
            while not res["records"] and now_us() < deadline:
                units = cap.get_units(timeout=0.05)
                take(units, now_us())
                if cap.proc is None or cap.proc.poll() is not None:
                    break
            if not res["records"]:
                res["status"] = "failed"
                res["errors"].append("no access units received within %.1fs" % settings.startup_timeout_s)
                res["stderr_tail"] = cap.err_tail
            else:
                recs = res["records"]
                anchor = recs[0]["t_boundary_us"]
                t_poll_anchor = recs[0]["t_poll_us"]
                w0 = anchor + warmup_us
                w1 = w0 + dur_us
                res["window"] = {"warmup_s": float(settings.warmup_s), "duration_s": float(settings.duration_s),
                                 "anchor_us": anchor, "window_start_us": w0, "window_end_us": w1,
                                 "monitor_window_us": [t_poll_anchor + warmup_us, t_poll_anchor + warmup_us + dur_us],
                                 "clock": "host_monotonic_us"}
                while host_now() < w1:
                    units = cap.get_units(timeout=0.05)
                    take(units, now_us())
                    if cap.proc is None or cap.proc.poll() is not None:
                        early_exit = True
                        break
                take(cap.get_units(timeout=0.02), now_us())
        if started:
            t_stop_call = now_us()
            p = cap.proc
            try:
                cap.stop()
            except Exception as exc:
                res["warnings"].append("cap.stop raised: %r" % (exc,))
            if p is not None:
                try:
                    proc_exit = p.wait(timeout=10.0)
                except Exception as exc:
                    res["warnings"].append("wait after kill failed: %r" % (exc,))
            t_exit = now_us()
            th = getattr(cap, "_thread", None)
            if th is not None:
                th.join(timeout=2.0)
            wdeadline = time.time() + 2.0
            while not getattr(cap, "stderr_thread_done", True) and time.time() < wdeadline:
                time.sleep(0.01)
            take(cap.get_units(timeout=0.02), now_us())
            t_stop_done = now_us()
    finally:
        samples = _stop_monitor(mon)

    stderr_lines = list(getattr(cap, "stderr_lines", []) or [])
    _write_lines(run_dir / "stderr.txt", stderr_lines)
    _write_jsonl(run_dir / "stderr_timed.jsonl", stderr_lines)
    _write_jsonl(run_dir / "old-log.jsonl", log_entries)
    native_perf = trace.native_perf_timed(stderr_lines)
    res["native_perf"] = native_perf
    res["artifacts"] = {"stderr": "stderr.txt", "stderr_timed": "stderr_timed.jsonl",
                        "old_log": "old-log.jsonl"}
    res["backend"] = used_backend or backend
    res["summary"] = {"backend": used_backend, "frames_seen": len(res["records"]),
                      "bytes_seen": sum(int(r.get("bytes") or 0) for r in res["records"]),
                      "capture_stats": dict(getattr(cap, "stats", {}) or {}),
                      "err_tail": getattr(cap, "err_tail", "")}
    if res["status"] == "failed":
        res["stderr_tail"] = res.get("stderr_tail") or getattr(cap, "err_tail", "")
    if early_exit:
        res["warnings"].append("capture_process_exited_before_window_end")
    if getattr(cap, "error", None) and not early_exit and res["status"] == "ok":
        res["notes"].append("Capture.error after stop: %s" % cap.error)

    window = res.get("window")
    timing = {"launch_us": t_launch, "start_return_us": t_start_return,
              "stop_call_us": t_stop_call, "exit_us": t_exit, "stop_done_us": t_stop_done,
              "exit_code": proc_exit}
    if t_start_return is not None:
        timing["startup_ms"] = round((t_start_return - t_launch) / 1000.0, 3)
    if window:
        timing["first_frame_ms"] = round((window["anchor_us"] - t_launch) / 1000.0, 3)
    if t_exit is not None:
        timing["wall_ms"] = round((t_exit - t_launch) / 1000.0, 3)
        timing["duration_ms"] = timing["wall_ms"]
    if t_stop_call is not None and t_exit is not None:
        timing["stop_ms"] = round((t_exit - t_stop_call) / 1000.0, 3)
    res["timing"] = timing

    if window:
        res["resources"] = _resource_summary(samples, mon, window["monitor_window_us"][0], window["monitor_window_us"][1])
    else:
        res["resources"] = _resource_summary(samples, mon, None, None)

    events = _synth_old_trace(res["records"], native_perf, res["backend"], res["summary"])
    _write_jsonl(run_dir / "trace.jsonl", events)
    res["artifacts"]["trace"] = "trace.jsonl"
    if window:
        res["clock_map"] = {
            "kind": "old_capture_host_clock",
            "note": "Access-unit stamps come from host/clock.py now_us() (time.monotonic*1e6, shared per read chunk). Window [start,end) is in that clock. Monitor samples use perf_counter_ns()//1000; monitor_window_us was anchored on the python receipt time of the first chunk.",
            "host_to_py_estimate_us": (res["records"][0]["t_poll_us"] - res["records"][0]["t_stamp_us"]) if res["records"] else None,
            "monitor_window_us": window["monitor_window_us"],
        }
    return res


# --------------------------------------------------------------------------
# native-direct (DroidCapture.exe --verbose, stdout read directly)
# --------------------------------------------------------------------------
def native_direct_command(hc, cap, settings, gop):
    """Build the DroidCapture argv through the old Capture helper (read-only)."""
    return [str(x) for x in cap._native_command(int(settings.width), int(settings.height),
                                                int(settings.fps), gop)]


def run_native_direct(settings, run_dir):
    repo = Path(settings.repo).resolve()
    hc = load_old_capture(repo)
    rect = settings.rect_dict()
    cfg = old_capture_cfg(settings, "native")
    res = _new_result(settings)
    cap = hc.Capture(cfg, rect)
    _apply_native_override(cap, settings)
    native_path = resolve_native_exe(settings, repo)
    res["files"] = {"native": str(native_path), "ffmpeg": str(resolve_ffmpeg_exe(settings, repo))}
    orig_native = hc.paths.native_exe
    patched = False
    cmd = None
    try:
        try:
            if settings.native_exe:
                hc.paths.native_exe = lambda: str(native_path)
                patched = True
            try:
                cmd = native_direct_command(hc, cap, settings, cfg["gop"])
            except Exception as exc:
                res["status"] = "failed"
                res["errors"].append("cannot build DroidCapture command: %s: %s" % (type(exc).__name__, exc))
                cmd = None
        finally:
            if patched:
                hc.paths.native_exe = orig_native
    except Exception as exc:
        res["status"] = "failed"
        res["errors"].append("native-direct setup: %s: %s" % (type(exc).__name__, exc))
        cmd = None
    if cmd is None:
        return res
    if "--verbose" not in cmd:
        cmd = cmd + ["--verbose"]
    res["commands"].append({"role": "native-direct", "argv": cmd, "cwd": str(repo)})
    res["capture_meta"] = {"runner": "native-direct", "cfg": cfg, "rect": rect,
                           "fps_target": int(settings.fps),
                           "adapter": cap.dda_adapter, "output": cap.dda_output, "gpu": cap.dda_gpu,
                           "arrival_clock": "python perf_counter_ns us; native t_out_us shares the same QPC epoch",
                           "fresh_note": "fresh/enc_ms parse from DroidCapture --verbose frame lines; t_stamp_us is the python receipt time of the stdout chunk (stamp->send excluded, no socket in this arm)"}
    res["files"].update({"adapter": cap.dda_adapter, "output": cap.dda_output})

    recs = res["records"]
    stderr_all = []
    lock = threading.Lock()
    mon = make_monitor(settings)
    if mon is not None:
        mon.start()
    t_launch = now_us()
    t_stop_call = t_exit = t_stop_done = None
    proc_exit = None
    early_exit = False
    proc = None
    samples = []
    try:
        try:
            proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                    stdin=subprocess.DEVNULL, creationflags=CREATE_NO_WINDOW,
                                    cwd=str(repo))
        except OSError as exc:
            res["status"] = "failed"
            res["errors"].append("cannot start DroidCapture: %s: %s" % (type(exc).__name__, exc))
        if proc is not None:
            def stdout_reader():
                buf = b""
                fd = proc.stdout.fileno()
                while True:
                    try:
                        chunk = os.read(fd, 65536)
                    except Exception:
                        break
                    if not chunk:
                        break
                    stamp = now_us()
                    buf += chunk
                    try:
                        units, buf = hc.split_access_units(buf, cap.codec)
                    except Exception:
                        units = []
                    if units:
                        with lock:
                            for u in units:
                                recs.append({"seq": len(recs), "key": bool(u[1]), "bytes": len(u[0]),
                                             "t_stamp_us": stamp, "t_recv_us": stamp,
                                             "t_boundary_us": stamp, "fresh": None, "enc_ms": None,
                                             "backend": "native"})

            def stderr_reader():
                try:
                    for raw in proc.stderr:
                        t = now_us()
                        line = raw.decode("utf-8", "replace").rstrip("\r\n")
                        with lock:
                            stderr_all.append({"t_recv_us": t, "line": line})
                except Exception:
                    pass

            th_out = threading.Thread(target=stdout_reader, name="stage5-native-stdout", daemon=True)
            th_err = threading.Thread(target=stderr_reader, name="stage5-native-stderr", daemon=True)
            th_out.start()
            th_err.start()
            deadline = t_launch + int(float(settings.startup_timeout_s) * 1e6)
            while now_us() < deadline and proc.poll() is None:
                with lock:
                    n = len(recs)
                if n:
                    break
                time.sleep(0.005)
            if not recs:
                res["status"] = "failed"
                res["errors"].append("no access units received within %.1fs" % settings.startup_timeout_s)
            else:
                warmup_us = int(round(float(settings.warmup_s) * 1e6))
                dur_us = int(round(float(settings.duration_s) * 1e6))
                with lock:
                    anchor = recs[0]["t_boundary_us"]
                w0 = anchor + warmup_us
                w1 = w0 + dur_us
                while now_us() < w1:
                    if proc.poll() is not None:
                        early_exit = True
                        break
                    time.sleep(0.01)
                res["window"] = {"warmup_s": float(settings.warmup_s), "duration_s": float(settings.duration_s),
                                 "anchor_us": anchor, "window_start_us": w0, "window_end_us": w1,
                                 "monitor_window_us": [w0, w1], "clock": "perf_counter_us"}
            t_stop_call = now_us()
            try:
                proc.kill()
            except Exception:
                pass
            try:
                proc_exit = proc.wait(timeout=10.0)
            except Exception as exc:
                res["warnings"].append("wait after kill failed: %r" % (exc,))
            t_exit = now_us()
            th_out.join(timeout=3.0)
            th_err.join(timeout=3.0)
            t_stop_done = now_us()
    finally:
        samples = _stop_monitor(mon)

    with lock:
        stderr_lines = list(stderr_all)
    _write_lines(run_dir / "stderr.txt", stderr_lines)
    _write_jsonl(run_dir / "stderr_timed.jsonl", stderr_lines)
    res["artifacts"] = {"stderr": "stderr.txt", "stderr_timed": "stderr_timed.jsonl"}
    frames = []
    for item in stderr_lines:
        vf = trace.parse_verbose_frame(item["line"])
        if vf is not None:
            vf["t_recv_us"] = item["t_recv_us"]
            frames.append(vf)
    native_perf = trace.native_perf_timed(stderr_lines)
    res["native_perf"] = native_perf
    _write_jsonl(run_dir / "native_frames.jsonl", frames)
    res["artifacts"]["native_frames"] = "native_frames.jsonl"
    res["summary"] = {"frames_verbose": len(frames), "native_perf_windows": len(native_perf),
                      "backend": "native"}

    with lock:
        recs_snapshot = list(res["records"])
    for i, vf in enumerate(frames):
        if i < len(recs_snapshot) and recs_snapshot[i].get("fresh") is None:
            r = recs_snapshot[i]
            r["fresh"] = bool(vf["fresh"])
            r["enc_ms"] = float(vf["enc_ms"])
            r["native_frame"] = int(vf["frame"])
            r["native_t_out_raw_us"] = int(vf["t_out_us"])
    res["capture_meta"]["frames_verbose"] = len(frames)
    res["capture_meta"]["frames_paired"] = min(len(frames), len(recs_snapshot))
    res["capture_meta"]["frames_captured_units"] = len(recs_snapshot)
    if len(frames) != len(recs_snapshot):
        res["notes"].append("verbose frame lines (%d) != captured AUs (%d); paired FIFO up to the shorter list" % (len(frames), len(recs_snapshot)))

    pairs = [(int(r["t_stamp_us"]), int(r["native_t_out_raw_us"])) for r in recs_snapshot
             if r.get("native_t_out_raw_us") is not None and r.get("t_stamp_us") is not None]
    if pairs:
        diffs = sorted(ts - to for ts, to in pairs)
        med = diffs[len(diffs) // 2]
        if -1_000_000 <= med <= 5_000_000:
            for r in recs_snapshot:
                if r.get("native_t_out_raw_us") is not None:
                    r["native_t_out_us"] = r["native_t_out_raw_us"]
            res["capture_meta"]["aligner_applied"] = True
            res["capture_meta"]["aligner_offset_us_min"] = diffs[0]
            res["capture_meta"]["raw_stamp_minus_t_out_us"] = {"min": diffs[0], "p50": med, "max": diffs[-1]}
            trace.apply_native_aligner(recs_snapshot)
        else:
            res["capture_meta"]["aligner_applied"] = False
            res["notes"].append("native t_out epoch differs from perf_counter (median receipt-minus-t_out %.1f ms); per-AU latency segments skipped" % (med / 1000.0))

    err_tail = "\n".join(x["line"] for x in stderr_lines[-40:])
    res["stderr_tail"] = err_tail[-3000:]
    if early_exit:
        res["warnings"].append("capture_process_exited_before_window_end")
    if proc is not None and proc_exit not in (0, None) and not early_exit and res["status"] == "ok":
        res["notes"].append("DroidCapture exit code after bench kill: %s" % proc_exit)

    window = res.get("window")
    timing = {"launch_us": t_launch, "stop_call_us": t_stop_call, "exit_us": t_exit,
              "stop_done_us": t_stop_done, "exit_code": proc_exit}
    if window:
        timing["first_frame_ms"] = round((window["anchor_us"] - t_launch) / 1000.0, 3)
        timing["startup_ms"] = timing["first_frame_ms"]
        timing["wall_ms"] = round((t_exit - t_launch) / 1000.0, 3) if t_exit else None
        timing["duration_ms"] = timing["wall_ms"]
        timing["stop_ms"] = round((t_exit - t_stop_call) / 1000.0, 3) if (t_exit and t_stop_call) else None
    res["timing"] = timing
    if window:
        res["resources"] = _resource_summary(samples, mon, window["monitor_window_us"][0], window["monitor_window_us"][1])
        res["clock_map"] = {"kind": "perf_counter_us",
                            "note": "t_stamp_us = python perf_counter_ns()//1000 at stdout os.read return; native t_out_us (QPC since boot) adopted as native_t_out_us after a plausibility check; window and monitor samples share the same clock. Aligner: offset = min observed (t_stamp - native_t_out); t_enc_done_est = min(native_t_out + offset, t_stamp); t_enc_start_est = t_enc_done_est - enc_ms. The best-case stdout receipt delay is normalised to zero, so stamp-minus-done and enc_start_to_stamp are conservative (lower-bound) estimates of the absolute pipeline delay; raw stamp-minus-t_out stats are in capture_meta.raw_stamp_minus_t_out_us.",
                            "aligner_offset_us_min": res["capture_meta"].get("aligner_offset_us_min"),
                            "aligner_applied": res["capture_meta"].get("aligner_applied")}
    else:
        res["resources"] = _resource_summary(samples, mon, None, None)

    events = _synth_old_trace(recs_snapshot, native_perf, "native", res["summary"], clock="perf_counter_us")
    _write_jsonl(run_dir / "trace.jsonl", events)
    res["artifacts"]["trace"] = "trace.jsonl"
    return res


# --------------------------------------------------------------------------
# Rust arms
# --------------------------------------------------------------------------
def _rect_arg(settings):
    r = settings.rect_dict()
    return "%d,%d,%d,%d" % (r["left"], r["top"], r["width"], r["height"])


def _common_media_args(settings):
    args = ["--width", str(int(settings.width)), "--height", str(int(settings.height)),
            "--fps", str(int(settings.fps)), "--encoder", settings.encoder_name(),
            "--codec", str(settings.codec), "--quality", str(int(settings.quality)),
            "--bitrate", ("%g" % float(settings.bitrate_mbps)),
            "--rate-control", str(settings.rate_control), "--preset", str(settings.preset),
            "--draw-mouse", "1" if settings.draw_mouse else "0", "--rect", _rect_arg(settings)]
    if settings.gop is not None:
        args += ["--gop", str(int(settings.gop))]
    if settings.adapter is not None:
        args += ["--adapter", str(settings.adapter)]
    if settings.output is not None:
        args += ["--output", str(settings.output)]
    if settings.dda_adapter is not None:
        args += ["--dda-adapter", str(settings.dda_adapter)]
    if settings.dda_output_idx is not None:
        args += ["--dda-output-idx", str(settings.dda_output_idx)]
    args += list(settings.dx_extra or [])
    return args


def rust_media_command(settings, exe, trace_path, total_s):
    backend = RUST_MEDIA_ARMS[settings.arm]
    return [str(exe), "media", "capture", "--backend", backend] + _common_media_args(settings) + [
        "--duration", ("%g" % float(total_s)), "--trace", str(trace_path), "--json",
        "--root", str(Path(settings.repo).resolve())]


def _apply_session_summary_timing(timing, summary):
    """Add dx-app session's own duration/stop timing from the --json summary.

    The session process exits on its own, so the runner has no stop command to time.
    dx-app still reports summary.elapsed_ms (process lifetime, measured from launch)
    and summary.stop.{capture_stop_ms,server_stop_ms,elapsed_ms}.  stop_ms follows the
    capture-stop duration so it is comparable with native-direct / rust media stop_ms.
    """
    if not isinstance(summary, dict):
        return timing
    if _is_number(summary.get("elapsed_ms")):
        timing["elapsed_ms"] = summary.get("elapsed_ms")
        timing["duration_ms"] = summary.get("elapsed_ms")
        timing["duration_ms_source"] = "summary.elapsed_ms"
    st = summary.get("stop")
    if isinstance(st, dict):
        detail = {"state": st.get("state"), "already_stopped": st.get("already_stopped")}
        for k in ("capture_stop_ms", "server_stop_ms", "elapsed_ms"):
            if _is_number(st.get(k)):
                detail[k] = st.get(k)
        timing["stop_detail"] = detail
        if _is_number(st.get("capture_stop_ms")):
            timing["stop_ms"] = st.get("capture_stop_ms")
            timing["stop_ms_source"] = "summary.stop.capture_stop_ms"
        elif _is_number(st.get("elapsed_ms")):
            timing["stop_ms"] = st.get("elapsed_ms")
            timing["stop_ms_source"] = "summary.stop.elapsed_ms"
    return timing

def rust_session_command(settings, exe, trace_path, total_s):
    repo = Path(settings.repo).resolve()
    cmd = [str(exe), "session", "run", "--capture", str(settings.session_capture or "native")]
    cmd += _common_media_args(settings)
    cmd += ["--ensure-reverse"]
    if settings.session_launch:
        cmd += ["--launch"]
    cmd += ["--duration", ("%g" % float(total_s)),
            "--trace", str(trace_path), "--json", "--root", str(repo)]
    if settings.serial:
        cmd += ["--serial", str(settings.serial)]
    adb = settings.adb or str(repo / "tools" / "platform-tools" / "adb.exe")
    cmd += ["--adb", str(adb)]
    return cmd


def parse_summary_json(text):
    """Find the JSON summary object printed by --json (stdout may be noisy)."""
    s = (text or "").strip()
    if not s:
        return None
    try:
        obj = json.loads(s)
        if isinstance(obj, dict):
            return obj
    except Exception:
        pass
    lines = s.splitlines()
    for i in range(len(lines) - 1, -1, -1):
        if lines[i].lstrip().startswith("{"):
            try:
                obj = json.loads("\n".join(lines[i:]))
                if isinstance(obj, dict):
                    return obj
            except Exception:
                continue
    return None


def _is_number(v):
    return isinstance(v, (int, float)) and not isinstance(v, bool)


def records_from_trace_events(events):
    """Normalise dx-app trace 'capture' events into per-AU records."""
    recs = []
    for ev in events or []:
        if not isinstance(ev, dict) or ev.get("kind") != "capture":
            continue
        ts = ev.get("t_stamp_us")
        if not _is_number(ts):
            continue
        seq = ev.get("seq")
        rec = {"seq": seq if isinstance(seq, int) else len(recs),
               "t_stamp_us": int(ts), "t_recv_us": int(ts), "t_boundary_us": int(ts),
               "bytes": ev.get("bytes"), "key": bool(ev.get("keyframe")),
               "fresh": ev.get("fresh") if isinstance(ev.get("fresh"), bool) else None,
               "enc_ms": ev.get("enc_ms") if _is_number(ev.get("enc_ms")) else None,
               "native_frame": ev.get("native_frame"),
               "native_t_out_us": ev.get("native_t_out_us") if _is_number(ev.get("native_t_out_us")) else None,
               "native_t_enc_done_est_us": ev.get("native_t_enc_done_est_us") if _is_number(ev.get("native_t_enc_done_est_us")) else None,
               "native_t_enc_start_est_us": ev.get("native_t_enc_start_est_us") if _is_number(ev.get("native_t_enc_start_est_us")) else None,
               "backend": ev.get("backend"), "trace_seq": seq}
        recs.append(rec)
    recs.sort(key=lambda r: (r["t_stamp_us"], r["seq"] if isinstance(r["seq"], int) else 0))
    return recs


def _native_perf_from_summary(summary):
    if not isinstance(summary, dict):
        return []
    out = []
    arr = summary.get("native_perf")
    if isinstance(arr, list):
        for item in arr:
            if not isinstance(item, dict):
                continue
            perf_src = item.get("perf") if isinstance(item.get("perf"), dict) else item
            p = trace.normalize_native_perf(perf_src)
            if not p:
                continue
            t = item.get("t_us") if item.get("t_us") is not None else item.get("t_recv_us")
            p["t_us"] = t
            p["source"] = "summary_native_perf"
            out.append(p)
    if not out and isinstance(summary.get("last_native_perf"), dict):
        p = trace.normalize_native_perf(summary["last_native_perf"])
        if p:
            p["t_us"] = None
            p["source"] = "summary_last_native_perf"
            out.append(p)
    return out


def trace_clock_map(t_launch, anchor):
    """Map dx-app trace timestamps (u64 host monotonic) onto the python clock.

    dx_core::clock::monotonic_us is elapsed since the process's first clock
    call (relative, small numbers).  If a build ever emits an absolute epoch
    (close to perf_counter), detect that and use it directly.
    """
    if anchor is not None and abs(anchor - t_launch) < 60_000_000:
        return {"mode": "absolute_epoch", "base_us": 0,
                "note": "trace t_stamp_us is close to python perf_counter; used as-is"}
    return {"mode": "relative_to_process", "base_us": int(t_launch),
            "note": "trace t_stamp_us is elapsed since dx-app clock init (~process start); python time = t_launch + trace t. Error is process spawn + clock-init latency (ms to tens of ms)."}


def _read_text(path):
    try:
        return Path(path).read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""


def run_rust_media(settings, run_dir):
    res = _new_result(settings)
    repo = Path(settings.repo).resolve()
    exe = resolve_dx_app(settings)
    trace_path = run_dir / "trace.jsonl"
    if trace_path.exists():
        trace_path.unlink()
    total_s = settings.total_duration_s()
    cmd = rust_media_command(settings, exe, trace_path, total_s)
    res["commands"].append({"role": "dx-app media capture", "argv": cmd, "cwd": str(repo)})
    res["files"] = {"dx_app": str(exe)}
    res["capture_meta"] = {"runner": "dx-app media capture", "fps_target": int(settings.fps),
                           "requested_total_duration_s": total_s,
                           "fresh_note": "fresh_ratio from per-AU trace fresh flags (rust)",
                           "trace_clock": "dx-app t_stamp_us (u64 host monotonic us)"}
    stdout_path = run_dir / "stdout.txt"
    stderr_path = run_dir / "stderr.txt"
    mon = make_monitor(settings)
    if mon is not None:
        mon.start()
    t_launch = now_us()
    t_exit = None
    t_stop_call = None
    timed_out = False
    rc = None
    samples = []
    try:
        with open(stdout_path, "wb") as fo, open(stderr_path, "wb") as fe:
            try:
                proc = subprocess.Popen(cmd, stdout=fo, stderr=fe, stdin=subprocess.DEVNULL,
                                        creationflags=CREATE_NO_WINDOW, cwd=str(repo))
            except OSError as exc:
                res["status"] = "failed"
                res["errors"].append("cannot start dx-app: %s: %s" % (type(exc).__name__, exc))
                proc = None
            if proc is not None:
                try:
                    rc = proc.wait(timeout=float(settings.startup_timeout_s) + total_s + 30.0)
                except subprocess.TimeoutExpired:
                    timed_out = True
                    t_stop_call = now_us()
                    try:
                        proc.kill()
                    except Exception:
                        pass
                    rc = proc.wait(timeout=10.0)
                t_exit = now_us()
    finally:
        samples = _stop_monitor(mon)

    out_text = _read_text(stdout_path)
    err_text = _read_text(stderr_path)
    summary = parse_summary_json(out_text)
    res["summary"] = summary
    res["artifacts"] = {"stdout": "stdout.txt", "stderr": "stderr.txt"}
    res["stderr_tail"] = err_text[-3000:]
    res["backend"] = (summary or {}).get("backend")
    if timed_out:
        res["warnings"].append("dx-app did not exit in time; killed by bench")
    tr = {"events": [], "bad_lines": 0, "counts": {}, "summaries": []}
    if trace_path.is_file():
        tr = trace.load_trace(trace_path)
        res["artifacts"]["trace"] = "trace.jsonl"
    else:
        res["warnings"].append("trace file missing: %s" % trace_path.name)
    events = tr["events"]
    records = records_from_trace_events(events)
    res["records"] = records
    res["trace_events"] = events
    native_perf = trace.native_perf_from_trace(events)
    if not native_perf:
        native_perf = _native_perf_from_summary(summary)
        if native_perf:
            res["notes"].append("native perf windows taken from the --json summary (no native_perf trace events)")
    res["native_perf"] = native_perf
    res["capture_meta"]["trace_counts"] = tr["counts"]
    res["capture_meta"]["trace_bad_lines"] = tr["bad_lines"]
    res["capture_meta"]["trace_events_total"] = len(events)
    if summary and summary.get("exit_code") not in (None, 0) and rc == 0:
        res["capture_meta"]["summary_exit_code"] = summary.get("exit_code")
        res["capture_meta"].setdefault("notes", []).append(
            "dx-app summary exit_code=%r for the capture child while the dx-app process exited 0 and ok=true (informational; the child is stopped at the end of the timed run)" % summary.get("exit_code"))
    if records and not any(r.get("fresh") is not None for r in records):
        res["capture_meta"].setdefault("notes", []).append(
            "dx-app trace has no per-AU fresh flags for this backend; fresh_ratio/repeats are unavailable for this arm")
    if records and not any(r.get("enc_ms") is not None for r in records):
        res["capture_meta"].setdefault("notes", []).append(
            "dx-app trace has no per-AU enc_ms for this backend; enc percentiles come only from native perf windows (none for ffmpeg backends)")

    ok = bool(summary) and bool(summary.get("ok", True)) and rc == 0 and not timed_out
    if summary is None:
        res["errors"].append("no --json summary on stdout (exit code %s); stderr tail: %s" % (rc, err_text.strip()[-500:]))
    elif summary.get("ok") is False:
        res["errors"].append("dx-app reported ok=false: %s" % json.dumps({k: summary.get(k) for k in ("error", "message", "backend") if summary.get(k) is not None}, ensure_ascii=False)[:500])
    if rc not in (0, None) and ok:
        res["errors"].append("dx-app exit code %s" % rc)
    if timed_out:
        res["errors"].append("dx-app timed out")
    if not ok:
        res["status"] = "failed"
    expected_backend = RUST_MEDIA_ARMS[settings.arm]
    used = res.get("backend") or (summary or {}).get("backend")
    if ok and used and used != expected_backend:
        res["capture_meta"]["notes"] = list(res["capture_meta"].get("notes") or []) + [
            "backend_used=%s differs from requested %s" % (used, expected_backend)]
    if ok and not records:
        res["errors"].append("trace has no capture events")
        res["status"] = "failed"

    window = None
    if records:
        anchor = records[0]["t_stamp_us"]
        warmup_us = int(round(float(settings.warmup_s) * 1e6))
        dur_us = int(round(float(settings.duration_s) * 1e6))
        w0 = anchor + warmup_us
        w1 = w0 + dur_us
        window = {"warmup_s": float(settings.warmup_s), "duration_s": float(settings.duration_s),
                  "anchor_us": anchor, "window_start_us": w0, "window_end_us": w1, "clock": "dx-app_monotonic_us"}
        res["window"] = window
        cm = trace_clock_map(t_launch, anchor)
        window["monitor_window_us"] = [cm["base_us"] + w0, cm["base_us"] + w1]
        res["clock_map"] = dict(cm, launch_us=t_launch, anchor_us=anchor,
                                monitor_window_us=window["monitor_window_us"])
    if res["status"] == "ok" and window:
        last_t = records[-1]["t_stamp_us"]
        if last_t < window["window_end_us"]:
            res["warnings"].append("trace_ends_%.1f_ms_before_window_end" % ((window["window_end_us"] - last_t) / 1000.0))

    timing = {"launch_us": t_launch, "exit_us": t_exit, "exit_code": rc}
    if summary and _is_number(summary.get("startup_ms")):
        timing["startup_ms"] = summary.get("startup_ms")
    if window:
        if "startup_ms" not in timing:
            timing["startup_ms"] = round(window["anchor_us"] / 1000.0, 3) if res["clock_map"]["mode"] == "relative_to_process" else round((window["anchor_us"] - t_launch) / 1000.0, 3)
        timing["first_frame_ms"] = timing["startup_ms"]
        if t_exit is not None:
            timing["wall_ms"] = round((t_exit - t_launch) / 1000.0, 3)
        if summary and _is_number(summary.get("duration_ms")):
            timing["duration_ms"] = summary.get("duration_ms")
        elif t_exit is not None:
            timing["duration_ms"] = timing["wall_ms"]
        timing["stop_ms"] = None  # dx-app exits on its own; no stop command in media capture
    res["timing"] = timing
    if window:
        res["resources"] = _resource_summary(samples, mon, window["monitor_window_us"][0], window["monitor_window_us"][1])
    else:
        res["resources"] = _resource_summary(samples, mon, None, None)
    return res


class LogcatCollector:
    """Collect adb logcat lines with python receipt timestamps (raw + parsed)."""

    def __init__(self, adb, serial=None, out_path=None, tag="DroidExtend"):
        self.adb = str(adb)
        self.serial = serial or ""
        self.out_path = Path(out_path) if out_path else None
        self.tag = tag
        self.proc = None
        self.lines = []
        self.error = None
        self._thread = None
        self._fh = None
        self._lock = threading.Lock()

    def command(self):
        cmd = [self.adb]
        if self.serial:
            cmd += ["-s", str(self.serial)]
        cmd += ["logcat", "-v", "threadtime", "%s:V" % self.tag, "*:S"]
        return cmd

    def start(self):
        if self.out_path is not None:
            self._fh = open(self.out_path, "wb")
        cmd = self.command()
        try:
            self.proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                         stdin=subprocess.DEVNULL, creationflags=CREATE_NO_WINDOW)
        except OSError as exc:
            self.error = "%s: %s" % (type(exc).__name__, exc)
            if self._fh is not None:
                try:
                    self._fh.close()
                except Exception:
                    pass
                self._fh = None
            raise
        self._thread = threading.Thread(target=self._reader, name="stage5-logcat-reader", daemon=True)
        self._thread.start()
        return self

    def _reader(self):
        p = self.proc
        try:
            while True:
                raw = p.stdout.readline()
                if not raw:
                    break
                t = now_us()
                line = raw.decode("utf-8", "replace").rstrip("\r\n")
                with self._lock:
                    self.lines.append({"t_recv_us": t, "line": line})
                if self._fh is not None:
                    try:
                        self._fh.write(raw if raw.endswith(b"\n") else raw + b"\n")
                        self._fh.flush()
                    except Exception:
                        pass
        except Exception as exc:
            self.error = "%s: %s" % (type(exc).__name__, exc)

    def stop(self, drain_s=0.0, timeout_s=5.0):
        if drain_s and drain_s > 0:
            time.sleep(float(drain_s))
        p = self.proc
        if p is not None and p.poll() is None:
            try:
                p.kill()
            except Exception:
                pass
        if p is not None:
            try:
                p.wait(timeout=timeout_s)
            except Exception:
                pass
        if self._thread is not None:
            self._thread.join(timeout=max(1.0, timeout_s))
        if p is not None and p.stdout is not None:
            try:
                p.stdout.close()
            except Exception:
                pass
        if self._fh is not None:
            try:
                self._fh.close()
            except Exception:
                pass
            self._fh = None
        with self._lock:
            return list(self.lines)


def _adb_clear_logcat(adb, serial, timeout=20.0):
    cmd = [str(adb)]
    if serial:
        cmd += ["-s", str(serial)]
    cmd += ["logcat", "-c"]
    try:
        r = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout,
                           creationflags=CREATE_NO_WINDOW)
        return {"argv": cmd, "returncode": r.returncode, "stderr": (r.stderr or "")[-300:]}
    except Exception as exc:
        return {"argv": cmd, "error": "%s: %s" % (type(exc).__name__, exc)}


def _dxu1_from_texts(texts):
    out = []
    for line in texts or []:
        if not isinstance(line, str):
            continue
        try:
            d = stats.parse_dxu1(line)
        except Exception:
            d = None
        if d:
            out.append(d)
    return out


def run_rust_session(settings, run_dir):
    res = _new_result(settings)
    repo = Path(settings.repo).resolve()
    exe = resolve_dx_app(settings)
    adb = resolve_adb_exe(settings, repo)
    trace_path = run_dir / "trace.jsonl"
    if trace_path.exists():
        trace_path.unlink()
    logcat_path = run_dir / "logcat.txt"
    # dx-app session --duration is the whole process lifetime: init (server/reverse/adb +
    # capture start) eats into it. run4 measured ~5.97 s of init before the first capture.
    # Add an explicit allowance so that warmup+duration fit after the first frame.
    session_init_s = max(0.0, float(settings.session_init_s))
    total_s = round(settings.total_duration_s() + session_init_s, 3)
    cmd = rust_session_command(settings, exe, trace_path, total_s)
    res["commands"].append({"role": "dx-app session run", "argv": cmd, "cwd": str(repo)})
    res["files"] = {"dx_app": str(exe), "adb": str(adb)}
    res["capture_meta"] = {"runner": "dx-app session run", "fps_target": int(settings.fps),
                           "requested_total_duration_s": total_s,
                           "session_init_allowance_s": session_init_s,
                           "warmup_plus_duration_plus_slack_s": settings.total_duration_s(),
                           "capture_backend": settings.session_capture,
                           "trace_clock": "dx-app t_stamp_us (u64 host monotonic us)",
                           "phone_clock": "logcat line receipt time (python perf_counter us)"}
    stdout_path = run_dir / "stdout.txt"
    stderr_path = run_dir / "stderr.txt"
    device_actions = []
    if settings.force_stop:
        act = _adb_shell(adb, settings.serial, "am", "force-stop", settings.device_package)
        act["role"] = "force_stop"
        act["t_rel_ms"] = None
        device_actions.append(act)
    mon = make_monitor(settings)
    if mon is not None:
        mon.start()
    logcat = None
    logcat_started = False
    logcat_error = None
    logcat_lines = []
    if settings.logcat:
        if settings.logcat_clear:
            clr = _adb_clear_logcat(adb, settings.serial)
            res["commands"].append({"role": "adb logcat -c", "argv": clr.get("argv"), "returncode": clr.get("returncode"), "error": clr.get("error")})
            if clr.get("returncode") not in (0, None) or clr.get("error"):
                res["warnings"].append("logcat_clear_failed: %s" % (clr.get("stderr") or clr.get("error") or ("exit %s" % clr.get("returncode")))[:200])
        logcat = LogcatCollector(adb, settings.serial, logcat_path)
        res["commands"].append({"role": "adb logcat", "argv": logcat.command(), "cwd": str(repo)})
        try:
            logcat.start()
            logcat_started = True
        except Exception as exc:
            logcat_error = "%s: %s" % (type(exc).__name__, exc)
            logcat = None
    else:
        logcat_error = "logcat disabled (--no-logcat)"
    t_launch = now_us()
    t_exit = None
    t_stop_call = None
    rc = None
    timed_out = False
    samples = []
    wake_thread = None
    try:
        with open(stdout_path, "wb") as fo, open(stderr_path, "wb") as fe:
            try:
                proc = subprocess.Popen(cmd, stdout=fo, stderr=fe, stdin=subprocess.DEVNULL,
                                        creationflags=CREATE_NO_WINDOW, cwd=str(repo))
            except OSError as exc:
                res["status"] = "failed"
                res["errors"].append("cannot start dx-app: %s: %s" % (type(exc).__name__, exc))
                proc = None
            if proc is not None:
                if settings.wake_after_s and float(settings.wake_after_s) > 0:
                    wake_thread = threading.Thread(target=_device_wake_worker,
                                                   args=(settings, adb, t_launch, device_actions),
                                                   name="stage5-device-wake", daemon=True)
                    wake_thread.start()
                try:
                    rc = proc.wait(timeout=float(settings.startup_timeout_s) + total_s + 60.0)
                except subprocess.TimeoutExpired:
                    timed_out = True
                    t_stop_call = now_us()
                    try:
                        proc.kill()
                    except Exception:
                        pass
                    rc = proc.wait(timeout=10.0)
                t_exit = now_us()
    finally:
        if logcat is not None and logcat_started:
            try:
                logcat_lines = logcat.stop(drain_s=settings.logcat_drain_s)
            except Exception as exc:
                res["warnings"].append("logcat stop failed: %r" % (exc,))
        samples = _stop_monitor(mon)
    if wake_thread is not None:
        try:
            wake_thread.join(timeout=float(settings.startup_timeout_s) + 5.0)
        except Exception:
            pass
    res["device_actions"] = device_actions
    for act in device_actions:
        res["commands"].append({"role": "adb: %s" % act.get("role"), "argv": act.get("argv"),
                                "returncode": act.get("returncode"), "error": act.get("error"),
                                "t_rel_ms": act.get("t_rel_ms")})

    out_text = _read_text(stdout_path)
    err_text = _read_text(stderr_path)
    summary = parse_summary_json(out_text)
    res["summary"] = summary
    res["artifacts"] = {"stdout": "stdout.txt", "stderr": "stderr.txt"}
    res["stderr_tail"] = err_text[-3000:]
    res["backend"] = (summary or {}).get("backend") or (summary or {}).get("capture")
    if timed_out:
        res["warnings"].append("dx-app did not exit in time; killed by bench")
    if rc not in (0, None):
        res["errors"].append("dx-app exit code %s" % rc)
    if timed_out:
        res["errors"].append("dx-app timed out")
    if summary is None:
        res["errors"].append("no --json summary on stdout; stderr tail: %s" % err_text.strip()[-500:])
    elif summary.get("ok") is False:
        res["errors"].append("dx-app reported ok=false")
    if res["errors"]:
        res["status"] = "failed"
    tr = {"events": [], "bad_lines": 0, "counts": {}, "summaries": []}
    if trace_path.is_file():
        tr = trace.load_trace(trace_path)
        res["artifacts"]["trace"] = "trace.jsonl"
    else:
        res["warnings"].append("trace file missing: %s" % trace_path.name)
    events = tr["events"]
    records = records_from_trace_events(events)
    res["records"] = records
    res["trace_events"] = events
    native_perf = trace.native_perf_from_trace(events)
    if not native_perf:
        native_perf = _native_perf_from_summary(summary)
    res["native_perf"] = native_perf
    res["capture_meta"]["trace_counts"] = tr["counts"]
    res["capture_meta"]["trace_bad_lines"] = tr["bad_lines"]
    res["capture_meta"]["trace_events_total"] = len(events)
    if summary and summary.get("ok") is True and not records and res["status"] == "ok":
        res["errors"].append("trace has no capture events")
        res["status"] = "failed"

    if logcat_lines:
        res["artifacts"]["logcat"] = "logcat.txt"
    parsed = trace.parse_logcat_timed(logcat_lines) if logcat_lines else {"perf": [], "events": [], "other": [], "handshake": None}
    if logcat_error:
        res["warnings"].append("logcat_unavailable: %s" % logcat_error)
    elif not logcat_lines:
        res["warnings"].append("logcat_empty")

    window = None
    if records:
        anchor = records[0]["t_stamp_us"]
        warmup_us = int(round(float(settings.warmup_s) * 1e6))
        dur_us = int(round(float(settings.duration_s) * 1e6))
        w0 = anchor + warmup_us
        w1 = w0 + dur_us
        window = {"warmup_s": float(settings.warmup_s), "duration_s": float(settings.duration_s),
                  "anchor_us": anchor, "window_start_us": w0, "window_end_us": w1, "clock": "dx-app_monotonic_us"}
        cm = trace_clock_map(t_launch, anchor)
        window["monitor_window_us"] = [cm["base_us"] + w0, cm["base_us"] + w1]
        res["window"] = window
        res["clock_map"] = dict(cm, launch_us=t_launch, anchor_us=anchor,
                                monitor_window_us=window["monitor_window_us"])
        if records[-1]["t_stamp_us"] < w1:
            res["warnings"].append("trace_ends_%.1f_ms_before_window_end" % ((w1 - records[-1]["t_stamp_us"]) / 1000.0))
        pw0, pw1 = window["monitor_window_us"]
        perf_all = [p for p in parsed["perf"] if p.get("t_recv_us", 0) >= t_launch]
        perf_win = [p for p in perf_all if pw0 <= p.get("t_recv_us", 0) < pw1]
        phone_fallback = False
        if not perf_win and perf_all:
            perf_win = perf_all
            phone_fallback = True
            res["capture_meta"]["notes"] = list(res["capture_meta"].get("notes") or []) + [
                "phone_perf_window_fallback_to_all_session_lines (no perf line received inside the measurement window)"]
        res["phone_perf"] = perf_win
        res["phone_events"] = [e for e in parsed["events"] if e.get("t_recv_us", 0) >= t_launch]
        window["phone_window_us"] = [pw0, pw1]
        res["clock_map"]["phone_window_us"] = [pw0, pw1]
        res["clock_map"]["phone_window_rule"] = "logcat line receipt time within monitor_window_us (python clock=base+trace t)"
        res["capture_meta"]["phone_perf_lines_all"] = len(perf_all)
        res["capture_meta"]["phone_perf_lines_window"] = len(perf_win)
        res["capture_meta"]["phone_window_fallback"] = phone_fallback
    texts = []
    if isinstance(summary, dict):
        logs = summary.get("logs")
        if isinstance(logs, list):
            texts += [x for x in logs if isinstance(x, str)]
    texts += err_text.splitlines()
    texts += [x["line"] for x in logcat_lines if "DXU1" in x.get("line", "")]
    dxu1 = _dxu1_from_texts(texts)
    if not dxu1 and isinstance(summary, dict):
        cl = summary.get("client")
        ls = cl.get("last_stats") if isinstance(cl, dict) else None
        if isinstance(ls, dict) and any(ls.get(k) is not None for k in ("recv_fps", "shown_fps", "latency_ms")):
            dxu1 = [{"recv_fps": ls.get("recv_fps"), "shown_fps": ls.get("shown_fps"),
                     "kbps": ls.get("kbps"), "latency_ms": ls.get("latency_ms"),
                     "source": "summary.client.last_stats"}]
            res["capture_meta"]["dxu1_source"] = "summary.client.last_stats"
            res["capture_meta"]["summary_client_last_stats"] = dict(ls)
            res["capture_meta"]["notes"] = list(res["capture_meta"].get("notes") or []) + [
                "dxu1 (shown fps/client latency) unavailable in logcat/DXU1; used summary.client.last_stats (last snapshot, n=1), not a window mean"]
    res["dxu1"] = dxu1

    timing = {"launch_us": t_launch, "exit_us": t_exit, "exit_code": rc}
    if summary and _is_number(summary.get("startup_ms")):
        timing["startup_ms"] = summary.get("startup_ms")
    if window:
        if "startup_ms" not in timing:
            timing["startup_ms"] = round(window["anchor_us"] / 1000.0, 3) if res["clock_map"]["mode"] == "relative_to_process" else round((window["anchor_us"] - t_launch) / 1000.0, 3)
        timing["first_frame_ms"] = timing["startup_ms"]
        if t_exit is not None:
            timing["wall_ms"] = round((t_exit - t_launch) / 1000.0, 3)
        if summary and _is_number(summary.get("duration_ms")):
            timing["duration_ms"] = summary.get("duration_ms")
        elif t_exit is not None:
            timing["duration_ms"] = timing["wall_ms"]
        if t_stop_call is not None and t_exit is not None:
            timing["stop_ms"] = round((t_exit - t_stop_call) / 1000.0, 3)
        timing["logcat_stop_drain_ms"] = float(settings.logcat_drain_s) * 1000.0 if settings.logcat else None
        timing = _apply_session_summary_timing(timing, summary)
    res["timing"] = timing
    if window:
        res["resources"] = _resource_summary(samples, mon, window["monitor_window_us"][0], window["monitor_window_us"][1])
    else:
        res["resources"] = _resource_summary(samples, mon, None, None)
    return res


# --------------------------------------------------------------------------
# old-session (exploratory baseline: old host/session.py Session + old Capture)
# --------------------------------------------------------------------------
_OLD_SESSION_CACHE = {}


def load_old_session(repo):
    """Import host/session.py read-only (absolute host imports resolve via sys.path)."""
    repo = Path(repo).resolve()
    key = str(repo)
    if key in _OLD_SESSION_CACHE:
        return _OLD_SESSION_CACHE[key]
    hc = load_old_capture(repo)
    # host/session.py does `from capture import Capture`; make it pick the
    # private module instance we already loaded instead of executing it twice.
    if "capture" not in sys.modules:
        sys.modules["capture"] = hc
    name = "stage5_host_session"
    path = repo / "host" / "session.py"
    if not path.is_file():
        raise RunError("host/session.py not found under %s" % repo)
    if name in sys.modules:
        mod = sys.modules[name]
    else:
        spec = importlib.util.spec_from_file_location(name, path)
        mod = importlib.util.module_from_spec(spec)
        sys.modules[name] = mod
        try:
            spec.loader.exec_module(mod)
        except Exception:
            sys.modules.pop(name, None)
            raise
    _OLD_SESSION_CACHE[key] = mod
    return mod


def _adb_exec(adb, serial, *args, timeout=20.0):
    """Run a plain `adb [-s serial] <args...>` (e.g. reverse) and return a result dict."""
    cmd = [str(adb)]
    if serial:
        cmd += ["-s", str(serial)]
    cmd += [str(a) for a in args]
    t0 = now_us()
    try:
        r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace",
                           timeout=float(timeout), creationflags=CREATE_NO_WINDOW)
        return {"argv": cmd, "returncode": r.returncode, "ok": r.returncode == 0,
                "stdout": (r.stdout or "").strip()[-1000:], "stderr": (r.stderr or "").strip()[-1000:],
                "ms": round((now_us() - t0) / 1000.0, 1)}
    except Exception as exc:
        return {"argv": cmd, "returncode": None, "ok": False,
                "error": "%s: %s" % (type(exc).__name__, exc), "ms": round((now_us() - t0) / 1000.0, 1)}


def run_old_session(settings, run_dir):
    """Drive the old Python Session+StreamServer+Capture headlessly with a real phone.

    Read-only reuse: session_mod.Capture is pointed at an in-memory subclass for the
    duration of the run and restored afterwards.  We never call apply_display(),
    prepare_device(), set_touch(True) or shutdown(); the only lifecycle call is
    s.stop(restore_display=False, vdd_off=False).  adb reverse / force-stop /
    wake / am start / logcat are issued by this runner, mirroring run_rust_session.
    """
    repo = Path(settings.repo).resolve()
    hc = load_old_capture(repo)
    session_mod = load_old_session(repo)
    Rec = recording_capture_class(hc)
    backend = str(settings.session_capture or "native")
    rect = settings.rect_dict()
    adb = resolve_adb_exe(settings, repo)
    res = _new_result(settings)
    res["files"] = {"adb": str(adb), "native": str(resolve_native_exe(settings, repo)),
                    "ffmpeg": str(resolve_ffmpeg_exe(settings, repo))}
    log_entries = []
    records_all = []
    capture_instances = []

    def log(msg, *extra):
        log_entries.append({"t_us": now_us(), "line": str(msg),
                            "extra": [str(x) for x in extra] if extra else None})

    class SessionRecordingCapture(Rec):
        def __init__(self, cfg, rect_arg, log=None):
            super().__init__(cfg, rect_arg, log)
            self.instance_index = len(capture_instances)
            self.start_return_us = None
            capture_instances.append(self)
            if backend == "native":
                _apply_native_override(self, settings)

        def start(self):
            b = super().start()
            self.start_return_us = now_us()
            return b

        def get_units(self, timeout=1.0):
            units = super().get_units(timeout)
            t = now_us()
            if units:
                bname = getattr(self, "backend_used", None) or backend
                for u in units:
                    try:
                        data, key, st = u
                    except Exception:
                        continue
                    records_all.append({"seq": len(records_all), "key": bool(key),
                                        "bytes": len(data), "t_stamp_us": int(st),
                                        "t_recv_us": int(st), "t_boundary_us": int(st),
                                        "t_poll_us": t, "fresh": None, "enc_ms": None,
                                        "backend": bname, "capture_instance": self.instance_index})
            return units

    cfg = old_capture_cfg(settings, backend)
    res["capture_meta"] = {"runner": "old-session (host/session.py Session + recording Capture)",
                           "cfg": cfg, "rect": rect, "fps_target": int(settings.fps),
                           "capture_backend": backend,
                           "fresh_note": "old Capture does not expose per-AU fresh/enc; per-frame fields are None. Use native perf windows and the native-direct arm for fresh_ratio.",
                           "arrival_clock": "host clock.now_us (time.monotonic us); stamps are shared per read() chunk"}
    res["commands"].append({"role": "old-session start_stream",
                            "argv": ["<in-process>", "host/session.py", "Session.start_stream"],
                            "cfg": cfg, "rect": rect, "cwd": str(repo)})
    if settings.adapter is not None or settings.output is not None:
        res["notes"].append("--adapter/--output override applied to the old Session Capture instance")

    port = int(getattr(session_mod, "HOST_PORT", 27183))
    device_actions = []
    if settings.force_stop:
        act = _adb_shell(adb, settings.serial, "am", "force-stop", settings.device_package)
        act["role"] = "force_stop"
        act["t_rel_ms"] = None
        device_actions.append(act)
    rev = _adb_exec(adb, settings.serial, "reverse", "tcp:%d" % port, "tcp:%d" % port)
    res["commands"].append({"role": "adb reverse", "argv": rev.get("argv"),
                            "returncode": rev.get("returncode"), "error": rev.get("error")})
    if not rev.get("ok"):
        res["warnings"].append("adb_reverse_failed: %s" % (rev.get("stderr") or rev.get("error") or rev.get("returncode")))

    logcat = None
    logcat_started = False
    logcat_error = None
    logcat_lines = []
    logcat_path = run_dir / "logcat.txt"
    if settings.logcat:
        if settings.logcat_clear:
            clr = _adb_clear_logcat(adb, settings.serial)
            res["commands"].append({"role": "adb logcat -c", "argv": clr.get("argv"),
                                    "returncode": clr.get("returncode"), "error": clr.get("error")})
            if clr.get("returncode") not in (0, None) or clr.get("error"):
                res["warnings"].append("logcat_clear_failed: %s" % (clr.get("stderr") or clr.get("error") or ("exit %s" % clr.get("returncode")))[:200])
        logcat = LogcatCollector(adb, settings.serial, logcat_path)
        res["commands"].append({"role": "adb logcat", "argv": logcat.command(), "cwd": str(repo)})
        try:
            logcat.start()
            logcat_started = True
        except Exception as exc:
            logcat_error = "%s: %s" % (type(exc).__name__, exc)
            logcat = None
    else:
        logcat_error = "logcat disabled (--no-logcat)"

    mon = make_monitor(settings)
    if mon is not None:
        mon.start()
    t_launch = now_us()
    t_stream_return = None
    t_stop_call = None
    t_stop_return = None
    t_exit = None
    t_stop_done = None
    proc_exit = None
    window = None
    samples = []
    session_obj = None
    orig_capture_cls = None
    patched = False
    wake_thread = None
    snap = {}
    try:
        try:
            session_obj = session_mod.Session(log=log)
            s = session_obj
            try:
                s.cfg.update(dict(getattr(session_mod, "DEFAULTS", {})))
            except Exception:
                pass
            s.cfg.update(cfg)
            s.cfg["width"] = rect["width"]
            s.cfg["height"] = rect["height"]
            s.cfg["hz"] = int(settings.fps)
            s.cfg["touch"] = False
            s.cfg["match_phone"] = False
            s.cfg["auto_launch"] = False
            s.cfg["install_apk"] = False
            s.cfg["reinstall_apk"] = False
            s.rect = rect
            # s.adb / s.serial stay None: Session.stop() must not force-stop the app
            orig_capture_cls = session_mod.Capture
            session_mod.Capture = SessionRecordingCapture
            patched = True
            s.start_stream(port=port)
            t_stream_return = now_us()
            if settings.wake_after_s and float(settings.wake_after_s) > 0:
                wake_thread = threading.Thread(target=_device_wake_worker,
                                               args=(settings, adb, t_launch, device_actions),
                                               name="stage5-device-wake", daemon=True)
                wake_thread.start()
            warmup_us = int(round(float(settings.warmup_s) * 1e6))
            dur_us = int(round(float(settings.duration_s) * 1e6))
            deadline = now_us() + int(float(settings.startup_timeout_s) * 1e6)
            while not records_all and now_us() < deadline:
                if getattr(s, "fatal", None):
                    break
                time.sleep(0.05)
            if not records_all:
                res["status"] = "failed"
                res["errors"].append("old Session produced no access units within %.1fs (ever_client=%r, fatal=%r)"
                                       % (settings.startup_timeout_s, getattr(s, "_ever_client", None), getattr(s, "fatal", None)))
            else:
                anchor = records_all[0]["t_stamp_us"]
                t_poll_anchor = records_all[0]["t_poll_us"]
                w0 = anchor + warmup_us
                w1 = w0 + dur_us
                mw0 = t_poll_anchor + warmup_us
                mw1 = mw0 + dur_us
                window = {"warmup_s": float(settings.warmup_s), "duration_s": float(settings.duration_s),
                          "anchor_us": anchor, "window_start_us": w0, "window_end_us": w1,
                          "monitor_window_us": [mw0, mw1], "clock": "host_monotonic_us"}
                while now_us() < mw1:
                    if getattr(s, "fatal", None):
                        break
                    time.sleep(0.05)
        finally:
            s = session_obj
            if s is not None:
                try:
                    cap_now = getattr(s, "capture", None)
                    proc = getattr(cap_now, "proc", None) if cap_now is not None else None
                    srv = getattr(s, "server", None)
                    cs = getattr(srv, "client_stats", None) if srv is not None else None
                    snap = {"capture_stats": dict(getattr(cap_now, "stats", {}) or {}),
                            "server_stats": dict(getattr(srv, "stats", {}) or {}) if srv is not None else None,
                            "client_stats": dict(cs) if isinstance(cs, dict) else None,
                            "client_stats_at": getattr(srv, "client_stats_at", None) if srv is not None else None,
                            "ever_client": bool(getattr(s, "_ever_client", False)),
                            "stream_fps": getattr(s, "_stream_fps", None),
                            "session_stats": dict(getattr(s, "stats", {}) or {}),
                            "backend_used": getattr(cap_now, "backend_used", None) if cap_now is not None else None}
                    t_stop_call = now_us()
                    s.stop(restore_display=False, vdd_off=False)
                    t_stop_return = now_us()
                    if proc is not None:
                        try:
                            proc_exit = proc.wait(timeout=10.0)
                        except Exception as exc:
                            res["warnings"].append("wait after old-session stop failed: %r" % (exc,))
                    t_exit = now_us()
                    th = getattr(s, "_pump", None)
                    if th is not None:
                        th.join(timeout=2.0)
                    if cap_now is not None:
                        cth = getattr(cap_now, "_thread", None)
                        if cth is not None:
                            cth.join(timeout=1.0)
                        wdeadline = time.time() + 2.0
                        while not getattr(cap_now, "stderr_thread_done", True) and time.time() < wdeadline:
                            time.sleep(0.01)
                    t_stop_done = now_us()
                except Exception as exc:
                    res["warnings"].append("old-session stop raised: %s: %s" % (type(exc).__name__, exc))
    except Exception as exc:
        res["status"] = "failed"
        res["errors"].append("%s: %s" % (type(exc).__name__, exc))
        res["traceback"] = traceback.format_exc()[-4000:]
    finally:
        if patched:
            try:
                session_mod.Capture = orig_capture_cls
            except Exception:
                pass
        if wake_thread is not None:
            try:
                wake_thread.join(timeout=float(settings.startup_timeout_s) + 5.0)
            except Exception:
                pass
        if logcat is not None and logcat_started:
            try:
                logcat_lines = logcat.stop(drain_s=settings.logcat_drain_s)
            except Exception as exc:
                res["warnings"].append("logcat stop failed: %r" % (exc,))
        samples = _stop_monitor(mon)

    res["device_actions"] = device_actions
    for act in device_actions:
        res["commands"].append({"role": "adb: %s" % act.get("role"), "argv": act.get("argv"),
                                "returncode": act.get("returncode"), "error": act.get("error"),
                                "t_rel_ms": act.get("t_rel_ms")})
    res["records"] = list(records_all)
    stderr_lines = []
    for ci in capture_instances:
        stderr_lines += list(getattr(ci, "stderr_lines", []) or [])
    stderr_lines.sort(key=lambda r: r.get("t_recv_us", 0))
    _write_lines(run_dir / "stderr.txt", stderr_lines)
    _write_jsonl(run_dir / "stderr_timed.jsonl", stderr_lines)
    _write_jsonl(run_dir / "old-log.jsonl", log_entries)
    res["artifacts"].update({"stderr": "stderr.txt", "stderr_timed": "stderr_timed.jsonl",
                             "old_log": "old-log.jsonl"})
    native_perf = trace.native_perf_timed(stderr_lines)
    res["native_perf"] = native_perf
    last_cap = capture_instances[-1] if capture_instances else None
    res["backend"] = snap.get("backend_used") or backend
    res["stderr_tail"] = getattr(last_cap, "err_tail", "") if last_cap is not None else ""
    summary = {"backend": res["backend"], "frames_seen": len(records_all),
               "bytes_seen": sum(int(r.get("bytes") or 0) for r in records_all),
               "capture_instances": len(capture_instances), "ever_client": snap.get("ever_client"),
               "stream_fps": snap.get("stream_fps"), "capture_stats": snap.get("capture_stats"),
               "server_stats": snap.get("server_stats"), "client_stats": snap.get("client_stats"),
               "session_stats": snap.get("session_stats"),
               "frame_counts_by_instance": [sum(1 for r in records_all if r.get("capture_instance") == i) for i in range(len(capture_instances))],
               "err_tail": res["stderr_tail"][-1000:] if res["stderr_tail"] else ""}
    res["summary"] = summary
    if len(capture_instances) > 1:
        res["warnings"].append("old_session_capture_instances:%d" % len(capture_instances))

    if window:
        anchor = window["anchor_us"]
        w1 = window["window_end_us"]
        if records_all and records_all[-1]["t_stamp_us"] < w1:
            res["warnings"].append("trace_ends_%.1f_ms_before_window_end" % ((w1 - records_all[-1]["t_stamp_us"]) / 1000.0))
        parsed = trace.parse_logcat_timed(logcat_lines) if logcat_lines else {"perf": [], "events": [], "other": [], "handshake": None}
        if logcat_error:
            res["warnings"].append("logcat_unavailable: %s" % logcat_error)
        elif not logcat_lines:
            res["warnings"].append("logcat_empty")
        pw0, pw1 = window["monitor_window_us"]
        perf_all = [p for p in parsed["perf"] if p.get("t_recv_us", 0) >= t_launch]
        perf_win = [p for p in perf_all if pw0 <= p.get("t_recv_us", 0) < pw1]
        phone_fallback = False
        if not perf_win and perf_all:
            perf_win = perf_all
            phone_fallback = True
            res["capture_meta"]["notes"] = list(res["capture_meta"].get("notes") or []) + [
                "phone_perf_window_fallback_to_all_session_lines (no perf line received inside the measurement window)"]
        res["phone_perf"] = perf_win
        res["phone_events"] = [e for e in parsed["events"] if e.get("t_recv_us", 0) >= t_launch]
        window["phone_window_us"] = [pw0, pw1]
        res["capture_meta"]["phone_perf_lines_all"] = len(perf_all)
        res["capture_meta"]["phone_perf_lines_window"] = len(perf_win)
        res["capture_meta"]["phone_window_fallback"] = phone_fallback
        if logcat_lines:
            res["artifacts"]["logcat"] = "logcat.txt"
        res["clock_map"] = {"kind": "old_session_host_clock",
                             "note": "Access-unit stamps come from host/clock.py now_us() (time.monotonic*1e6). Window [start,end) is in that clock. Monitor samples and logcat receipt times use perf_counter_ns()//1000; monitor_window_us was anchored on the python receipt time of the first access unit (measured offset kept in host_to_py_estimate_us).",
                             "host_to_py_estimate_us": (records_all[0]["t_poll_us"] - records_all[0]["t_stamp_us"]) if records_all else None,
                             "monitor_window_us": [pw0, pw1], "phone_window_us": [pw0, pw1],
                             "launch_us": t_launch, "anchor_us": anchor,
                             "phone_window_rule": "logcat line receipt time within monitor_window_us (python clock)",
                             "monitor_window_rule": "t_poll_us of first access unit + warmup + duration"}
        res["capture_meta"]["trace_clock"] = "host clock.now_us"
        res["capture_meta"]["phone_clock"] = "logcat line receipt time (python perf_counter us)"
        res["capture_meta"]["notes"] = list(res["capture_meta"].get("notes") or []) + [
            "old-session: access-unit arrival uses host clock.now_us() (shared per read chunk); per-AU fresh and enc_ms are unavailable in the old Capture."]
    else:
        if logcat_error:
            res["warnings"].append("logcat_unavailable: %s" % logcat_error)
        if logcat_lines:
            res["artifacts"]["logcat"] = "logcat.txt"

    dxu1 = []
    cs = snap.get("client_stats")
    if isinstance(cs, dict):
        dxu1 = [{"recv_fps": cs.get("recv_fps"), "shown_fps": cs.get("shown_fps"),
                 "kbps": cs.get("kbps"), "latency_ms": cs.get("latency_ms"),
                 "source": "session.server.client_stats"}]
        res["capture_meta"]["dxu1_source"] = "session.server.client_stats"
        res["capture_meta"]["summary_client_last_stats"] = dict(cs)
        res["capture_meta"]["notes"] = list(res["capture_meta"].get("notes") or []) + [
            "dxu1 (shown fps/client latency) from old Session's server.client_stats (last uplink snapshot, n=1), not a window mean"]
    res["dxu1"] = dxu1

    timing = {"launch_us": t_launch, "start_stream_return_us": t_stream_return,
              "stop_call_us": t_stop_call, "stop_return_us": t_stop_return,
              "exit_us": t_exit, "stop_done_us": t_stop_done, "exit_code": proc_exit}
    first_cap = capture_instances[0] if capture_instances else None
    if first_cap is not None and getattr(first_cap, "start_return_us", None) is not None:
        timing["startup_ms"] = round((first_cap.start_return_us - t_launch) / 1000.0, 3)
        timing["startup_ms_source"] = "first Capture.start() return - t_launch"
    if t_stream_return is not None:
        timing["start_stream_return_ms"] = round((t_stream_return - t_launch) / 1000.0, 3)
    if window:
        timing["first_frame_ms"] = round((window["anchor_us"] - t_launch) / 1000.0, 3)
        if "startup_ms" not in timing:
            timing["startup_ms"] = timing["first_frame_ms"]
    if t_exit is not None:
        timing["wall_ms"] = round((t_exit - t_launch) / 1000.0, 3)
        timing["duration_ms"] = timing["wall_ms"]
    if t_stop_call is not None and t_exit is not None:
        timing["stop_ms"] = round((t_exit - t_stop_call) / 1000.0, 3)
        timing["stop_ms_source"] = "exit_us - stop_call_us (Session.stop + capture process wait)"
    if t_exit is not None and t_stop_return is not None:
        timing["stop_return_ms"] = round((t_stop_return - t_stop_call) / 1000.0, 3)
    timing["logcat_stop_drain_ms"] = float(settings.logcat_drain_s) * 1000.0 if settings.logcat else None
    res["timing"] = timing
    if window:
        res["resources"] = _resource_summary(samples, mon, window["monitor_window_us"][0], window["monitor_window_us"][1])
    else:
        res["resources"] = _resource_summary(samples, mon, None, None)
    res["window"] = window
    events = _synth_old_trace(res["records"], native_perf, res["backend"], summary, clock="host_monotonic_us")
    _write_jsonl(run_dir / "trace.jsonl", events)
    res["trace_events"] = events
    res["artifacts"]["trace"] = "trace.jsonl"
    if res["errors"] or res["status"] not in ("ok",):
        if res["status"] == "ok":
            res["status"] = "failed"
    return res


# --------------------------------------------------------------------------
# round directory, finalize, top-level entry
# --------------------------------------------------------------------------
def round_dir_for(settings):
    name = "%s-r%02d" % (settings.arm, int(settings.round_index))
    if settings.tag:
        name += "-" + str(settings.tag)
    return Path(settings.out_dir) / name


def finalize_round(settings, run_dir, res, started_at):
    errors = list(res.get("errors") or [])
    warnings = list(res.get("warnings") or [])
    metrics = None
    headline = {}
    validity = {"ok": False, "reasons": ["run_failed"], "warnings": []}
    status = res.get("status") or "ok"
    window = res.get("window")
    if status == "ok" and window:
        metrics = build_metrics(
            arm=settings.arm, warmup_s=window["warmup_s"], duration_s=window["duration_s"],
            window_start_us=window["window_start_us"], window_end_us=window["window_end_us"],
            records=res.get("records") or [], native_perf=res.get("native_perf") or [],
            phone_perf=res.get("phone_perf") or [], phone_events=res.get("phone_events") or [],
            trace_events=res.get("trace_events") or [], timing=res.get("timing") or {},
            resources=res.get("resources"), phone_window_us=window.get("phone_window_us"),
            dxu1=res.get("dxu1") or [], capture_meta=res.get("capture_meta") or {})
        headline = build_headline(metrics)
        validity = evaluate_validity(settings.arm, metrics)
        if not validity["ok"]:
            status = "invalid"
    elif status == "ok":
        status = "failed"
        errors.append("runner returned no measurement window")
    gpu = None
    r = res.get("resources") or {}
    if isinstance(r, dict) and isinstance(r.get("gpu"), dict):
        gpu = {k: r["gpu"].get(k) for k in ("name", "driver", "index")}
    files_for_env = dict(res.get("files") or {})
    dx_app_role = None
    if settings.arm == "old-session" and "dx_app" not in files_for_env:
        # The old-session arm does not invoke dx-app, but the frozen build hash in
        # force during a paired campaign is recorded for provenance.
        try:
            files_for_env["dx_app"] = str(resolve_dx_app(settings))
            dx_app_role = "frozen build under test (old-session arm does not invoke dx-app)"
        except Exception:
            pass
    try:
        env = collect_environment(settings.repo, files_for_env, gpu=gpu, display=False)
        if dx_app_role:
            env["dx_app_role"] = dx_app_role
    except Exception as exc:
        env = {"error": "%s: %s" % (type(exc).__name__, exc)}
    doc = {
        "schema": SCHEMA_ROUND,
        "tool_version": TOOL_VERSION,
        "extraction_revision": EXTRACTION_REVISION,
        "created": utc_now_iso(),
        "started_at": started_at,
        "arm": settings.arm,
        "round_index": int(settings.round_index),
        "tag": settings.tag or "",
        "repo": str(settings.repo),
        "run_dir": str(run_dir),
        "status": status,
        "valid": bool(validity.get("ok")),
        "error": "; ".join(errors) if errors else None,
        "errors": errors,
        "warnings": dedupe_keep_order(warnings + list(validity.get("warnings") or [])),
        "notes": res.get("notes") or [],
        "settings": settings.to_dict(),
        "config_hash": config_hash(settings.config_dict()),
        "commands": res.get("commands") or [],
        "artifacts": res.get("artifacts") or {},
        "environment": env,
        "clock_map": res.get("clock_map"),
        "window": window,
        "timing": res.get("timing") or {},
        "metrics": metrics,
        "headline": headline,
        "validity": validity,
        "summary": res.get("summary"),
        "stderr_tail": (res.get("stderr_tail") or "")[-3000:],
        "traceback": res.get("traceback"),
        "device_actions": res.get("device_actions") or [],
    }
    write_json(run_dir / "round.json", doc)
    return doc


def run_round(settings):
    """Run one round (any supported arm) and write <out>/<arm>-rNN[-tag]/round.json."""
    settings = normalize_settings(settings)
    if settings.arm not in SUPPORTED_ARMS:
        raise RunError("unsupported arm %r" % settings.arm)
    repo = Path(settings.repo).resolve()
    if not repo.is_dir():
        raise RunError("repo not found: %s" % repo)
    settings.repo = str(repo)
    out_dir = Path(settings.out_dir)
    ensure_dir(out_dir)
    run_dir = round_dir_for(settings)
    if run_dir.exists():
        if not settings.overwrite:
            raise FileExistsError("round dir exists: %s (pass --overwrite to replace)" % run_dir)
        if run_dir.resolve().parent != out_dir.resolve():
            raise RunError("refusing to replace %s (not directly under %s)" % (run_dir, out_dir))
        shutil.rmtree(run_dir)
    ensure_dir(run_dir)
    started_at = utc_now_iso()
    disp_before = display_layout()
    try:
        if settings.arm in OLD_ARMS:
            res = run_old_arm(settings, run_dir)
        elif settings.arm == "native-direct":
            res = run_native_direct(settings, run_dir)
        elif settings.arm in RUST_MEDIA_ARMS:
            res = run_rust_media(settings, run_dir)
        elif settings.arm == "old-session":
            res = run_old_session(settings, run_dir)
        else:
            res = run_rust_session(settings, run_dir)
    except Exception as exc:
        res = _new_result(settings)
        res["status"] = "failed"
        res["errors"].append("%s: %s" % (type(exc).__name__, exc))
        res["traceback"] = traceback.format_exc()[-4000:]
    doc = finalize_round(settings, run_dir, res, started_at)
    disp_after = display_layout()
    changed = disp_before != disp_after
    dpi_only = False
    if changed:
        # Logical bounds depend on whether *this python process* is DPI aware.
        # The old host modules make it DPI aware on import (2048x1280 -> 2560x1600
        # at 125% scaling) without touching the real display mode.  Treat that as
        # unchanged when devices, count and physical mode are identical.
        try:
            b = {m.get("device"): m for m in disp_before or []}
            a = {m.get("device"): m for m in disp_after or []}
            if len(disp_before or []) == len(disp_after or []) and set(b) == set(a) and all(
                    b[k].get("physical_width") == a[k].get("physical_width")
                    and b[k].get("physical_height") == a[k].get("physical_height")
                    and b[k].get("frequency_hz") == a[k].get("frequency_hz")
                    and b[k].get("bpp") == a[k].get("bpp")
                    and b[k].get("primary") == a[k].get("primary") for k in b):
                dpi_only = True
                changed = False
        except Exception:
            pass
    doc["display"] = {"before": disp_before, "after": disp_after, "changed": changed,
                      "dpi_virtualization_only": dpi_only,
                      "note": "width/height are the DPI-virtualised monitor bounds seen by this non-DPI-aware python process (e.g. 2048x1280 at 125% scaling); physical_width/physical_height are the real current mode. dpi_virtualization_only=true means only these logical bounds changed (the python process became DPI aware), while device set and physical mode were identical"}
    if dpi_only:
        doc["warnings"] = dedupe_keep_order(list(doc.get("warnings") or []) + ["display_logical_bounds_changed_dpi_virtualization_only"])
    if changed:
        doc["warnings"] = list(doc.get("warnings") or []) + ["display_layout_changed_during_round"]
        val = doc.get("validity") or {"ok": False, "reasons": [], "warnings": []}
        if val.get("ok"):
            val["ok"] = False
            val["reasons"] = list(val.get("reasons") or []) + ["display_layout_changed_during_round"]
        doc["validity"] = val
        doc["valid"] = False
        doc["status"] = "invalid"
    write_json(run_dir / "round.json", doc)
    return doc


def load_round(round_dir):
    path = Path(round_dir) / "round.json"
    if not path.is_file():
        return None
    with open(path, "r", encoding="utf-8") as fh:
        return json.load(fh)


def discover_rounds(out_dir):
    """All round.json docs under out_dir (sorted by arm, round_index, tag)."""
    out_dir = Path(out_dir)
    docs = []
    if not out_dir.is_dir():
        return docs
    for p in sorted(out_dir.glob("*/round.json")):
        try:
            d = load_round(p.parent)
        except Exception:
            d = None
        if isinstance(d, dict):
            d["_path"] = str(p)
            docs.append(d)
    docs.sort(key=lambda d: (str(d.get("arm")), int(d.get("round_index") or 0), str(d.get("tag") or ""), str(d.get("run_dir"))))
    return docs
