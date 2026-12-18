"""Host resource sampling for the Stage-5 bench runner (stdlib only, Windows).

The sampler runs in a daemon thread next to the capture process and records
GPU (nvidia-smi util/mem/power/temp/clock) plus per-process CPU and RSS
(DroidCapture.exe / ffmpeg.exe / dx-app.exe and this host Python process).
Every sample carries a perf_counter-derived microsecond timestamp so the
runner can restrict summarisation to the post-warmup measurement window.

No nvidia-smi (or a failing one) is not an error: gpu is None and gpu_error
says why.  Nothing here touches the display or the phone.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import threading
import time

import stats

DEFAULT_PROC_NAMES = ["DroidCapture.exe", "ffmpeg.exe", "dx-app.exe"]
NVSMI_QUERY = (
    "index,name,utilization.gpu,utilization.memory,memory.used,memory.total,"
    "power.draw,power.limit,temperature.gpu,clocks.current.graphics,"
    "clocks.current.memory,driver_version"
)
NVSMI_FIELDS = [
    "index", "name", "utilization.gpu", "utilization.memory", "memory.used",
    "memory.total", "power.draw", "power.limit", "temperature.gpu",
    "clocks.current.graphics", "clocks.current.memory", "driver_version",
]

_HAS_WIN = os.name == "nt"

if _HAS_WIN:
    import ctypes
    from ctypes import wintypes

    class _FILETIME(ctypes.Structure):
        _fields_ = [("dwLowDateTime", wintypes.DWORD), ("dwHighDateTime", wintypes.DWORD)]

    class _PROCESS_MEMORY_COUNTERS(ctypes.Structure):
        _fields_ = [
            ("cb", wintypes.DWORD), ("PageFaultCount", wintypes.DWORD),
            ("PeakWorkingSetSize", ctypes.c_size_t), ("WorkingSetSize", ctypes.c_size_t),
            ("QuotaPeakPagedPoolUsage", ctypes.c_size_t), ("QuotaPagedPoolUsage", ctypes.c_size_t),
            ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t), ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
            ("PagefileUsage", ctypes.c_size_t), ("PeakPagefileUsage", ctypes.c_size_t),
        ]

    _psapi = ctypes.WinDLL("psapi", use_last_error=True)
    _kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)

    _psapi.EnumProcesses.argtypes = [ctypes.POINTER(wintypes.DWORD), wintypes.DWORD, ctypes.POINTER(wintypes.DWORD)]
    _psapi.EnumProcesses.restype = wintypes.BOOL
    _kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    _kernel32.OpenProcess.restype = wintypes.HANDLE
    _kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
    _kernel32.CloseHandle.restype = wintypes.BOOL
    _kernel32.QueryFullProcessImageNameW.argtypes = [wintypes.HANDLE, wintypes.DWORD, wintypes.LPWSTR, ctypes.POINTER(wintypes.DWORD)]
    _kernel32.QueryFullProcessImageNameW.restype = wintypes.BOOL
    _kernel32.GetProcessTimes.argtypes = [wintypes.HANDLE] + [ctypes.POINTER(_FILETIME)] * 4
    _kernel32.GetProcessTimes.restype = wintypes.BOOL
    _kernel32.GetSystemTimes.argtypes = [ctypes.POINTER(_FILETIME)] * 3
    _kernel32.GetSystemTimes.restype = wintypes.BOOL
    _psapi.GetProcessMemoryInfo.argtypes = [wintypes.HANDLE, ctypes.POINTER(_PROCESS_MEMORY_COUNTERS), wintypes.DWORD]
    _psapi.GetProcessMemoryInfo.restype = wintypes.BOOL

    def _ft(v):
        return (int(v.dwHighDateTime) << 32) | int(v.dwLowDateTime)

    def snapshot_processes():
        """Return {pid: {name, exe, cpu_s, rss_mb}} for readable processes."""
        out = {}
        arr = (wintypes.DWORD * 4096)()
        cb = wintypes.DWORD(0)
        if not _psapi.EnumProcesses(arr, ctypes.sizeof(arr), ctypes.byref(cb)):
            return out
        n = int(cb.value) // ctypes.sizeof(wintypes.DWORD)
        for i in range(n):
            pid = int(arr[i])
            if pid == 0:
                continue
            h = _kernel32.OpenProcess(0x1000 | 0x0010, False, pid)
            if not h:
                h = _kernel32.OpenProcess(0x1000, False, pid)
            if not h:
                continue
            try:
                buf = ctypes.create_unicode_buffer(1024)
                size = wintypes.DWORD(1024)
                if not _kernel32.QueryFullProcessImageNameW(h, 0, buf, ctypes.byref(size)):
                    continue
                exe = buf.value
                c, e, k, u = _FILETIME(), _FILETIME(), _FILETIME(), _FILETIME()
                cpu = None
                if _kernel32.GetProcessTimes(h, ctypes.byref(c), ctypes.byref(e), ctypes.byref(k), ctypes.byref(u)):
                    cpu = (_ft(k) + _ft(u)) / 1e7
                mem = _PROCESS_MEMORY_COUNTERS()
                mem.cb = ctypes.sizeof(mem)
                rss = None
                if _psapi.GetProcessMemoryInfo(h, ctypes.byref(mem), mem.cb):
                    rss = float(mem.WorkingSetSize) / (1024.0 * 1024.0)
                out[pid] = {"name": os.path.basename(exe).lower(), "exe": exe, "cpu_s": cpu, "rss_mb": rss}
            finally:
                _kernel32.CloseHandle(h)
        return out

    def snapshot_system_times():
        idle, kernel, user = _FILETIME(), _FILETIME(), _FILETIME()
        if not _kernel32.GetSystemTimes(ctypes.byref(idle), ctypes.byref(kernel), ctypes.byref(user)):
            return None
        return {"idle": _ft(idle) / 1e7, "kernel": _ft(kernel) / 1e7, "user": _ft(user) / 1e7}
else:  # pragma: no cover - tests run on Windows; keep import safe elsewhere
    def snapshot_processes():
        return {}

    def snapshot_system_times():
        return None


def _to_float(raw):
    if raw is None:
        return None
    s = str(raw).strip()
    if not s or "N/A" in s or "Not Supported" in s or s.lower() in ("na", "nan", "[unknown error]"):
        return None
    m = s.split()[0]
    try:
        v = float(m)
    except ValueError:
        return None
    if v != v:
        return None
    return v


def parse_nvidia_smi_output(text, gpu_index=0):
    """Parse the csv,noheader,nounits row for gpu_index; None if absent."""
    for line in (text or "").splitlines():
        line = line.strip()
        if not line:
            continue
        parts = [p.strip() for p in line.split(",")]
        if len(parts) > len(NVSMI_FIELDS):
            # the GPU name may itself contain a comma
            extra = len(parts) - len(NVSMI_FIELDS)
            parts = [parts[0], ",".join(parts[1:2 + extra])] + parts[2 + extra:]
        if len(parts) != len(NVSMI_FIELDS):
            continue
        rec = dict(zip(NVSMI_FIELDS, parts))
        try:
            idx = int(rec["index"])
        except ValueError:
            continue
        if gpu_index is not None and idx != int(gpu_index):
            continue
        return {
            "index": idx,
            "name": rec["name"],
            "util_pct": _to_float(rec["utilization.gpu"]),
            "mem_util_pct": _to_float(rec["utilization.memory"]),
            "mem_used_mb": _to_float(rec["memory.used"]),
            "mem_total_mb": _to_float(rec["memory.total"]),
            "power_w": _to_float(rec["power.draw"]),
            "power_limit_w": _to_float(rec["power.limit"]),
            "temp_c": _to_float(rec["temperature.gpu"]),
            "clock_graphics_mhz": _to_float(rec["clocks.current.graphics"]),
            "clock_mem_mhz": _to_float(rec["clocks.current.memory"]),
            "driver": rec["driver_version"].strip() or None,
        }
    return None


def resolve_nvidia_smi():
    found = shutil.which("nvidia-smi")
    if found:
        return found
    if os.name == "nt":
        cand = os.path.join(os.environ.get("SystemRoot", r"C:\Windows"), "System32", "nvidia-smi.exe")
        if os.path.exists(cand):
            return cand
    return None


def _query_gpu(nvidia_smi, gpu_index, timeout=2.0):
    cmd = [nvidia_smi, "--query-gpu=" + NVSMI_QUERY, "--format=csv,noheader,nounits"]
    kw = {"capture_output": True, "text": True, "timeout": timeout, "stdin": subprocess.DEVNULL,
          "encoding": "utf-8", "errors": "replace"}
    if os.name == "nt":
        kw["creationflags"] = getattr(subprocess, "CREATE_NO_WINDOW", 0)
    r = subprocess.run(cmd, **kw)
    if r.returncode != 0:
        raise RuntimeError("nvidia-smi exit %d: %s" % (r.returncode, (r.stderr or "").strip()[:200]))
    return parse_nvidia_smi_output(r.stdout, gpu_index)


def proc_key(image_name):
    """Normalise a process image name to a headline-friendly key."""
    n = (image_name or "").lower()
    if n.endswith(".exe"):
        n = n[:-4]
    return n.replace("-", "_").replace(".", "_").replace(" ", "_")


class ResourceMonitor:
    """Threaded sampler: GPU via nvidia-smi, CPU/RSS via Win32 process APIs."""

    def __init__(self, interval_s=0.5, proc_names=None, host_pid=None, nvidia_smi=None,
                 gpu_index=0, enabled=True, gpu_enabled=True):
        self.interval_s = max(0.05, float(interval_s))
        names = DEFAULT_PROC_NAMES if proc_names is None else proc_names
        self.proc_names = [str(n).strip().lower() for n in names if str(n).strip()]
        self.host_pid = int(host_pid if host_pid is not None else os.getpid())
        self.nvidia_smi = nvidia_smi
        self.gpu_index = int(gpu_index)
        self.enabled = bool(enabled)
        self.gpu_enabled = bool(gpu_enabled and nvidia_smi)
        self.samples = []
        self.gpu_error = None
        self.error = None
        self._gpu_disabled = not self.gpu_enabled
        self._gpu_failures = 0
        self._stop = threading.Event()
        self._thread = None
        self._prev_procs = {}
        self._prev_t = None
        self._prev_sys = None

    def start(self):
        if not self.enabled:
            return self
        self._thread = threading.Thread(target=self._loop, name="stage5-resource-monitor", daemon=True)
        self._thread.start()
        return self

    def _loop(self):
        while not self._stop.is_set():
            t0 = time.perf_counter()
            try:
                self.sample_once()
            except Exception as exc:  # keep sampling: a resource probe must not kill the round
                self.error = "%s: %s" % (type(exc).__name__, exc)
            remain = self.interval_s - (time.perf_counter() - t0)
            if remain > 0:
                self._stop.wait(remain)

    def sample_once(self):
        t_us = time.perf_counter_ns() // 1000
        t_mono = time.perf_counter()
        procs = snapshot_processes()
        sys_t = snapshot_system_times()
        by_name = {}
        for pid, info in procs.items():
            nm = info.get("name") or ""
            if pid == self.host_pid:
                key = "host"
            elif nm in self.proc_names:
                key = nm[:-4] if nm.endswith(".exe") else nm
            else:
                continue
            prev = self._prev_procs.get(pid)
            pct = None
            if (prev is not None and prev.get("cpu_s") is not None and info.get("cpu_s") is not None
                    and self._prev_t is not None):
                dt = t_mono - self._prev_t
                if dt > 0:
                    pct = max(0.0, (info["cpu_s"] - prev["cpu_s"]) / dt * 100.0)
            slot = by_name.setdefault(key, {"pct": 0.0, "rss_mb": 0.0, "procs": 0, "_has_pct": False})
            slot["procs"] += 1
            if pct is not None:
                slot["pct"] += pct
                slot["_has_pct"] = True
            if info.get("rss_mb") is not None:
                slot["rss_mb"] += info["rss_mb"]
        for slot in by_name.values():
            if not slot["_has_pct"]:
                slot["pct"] = None
            slot.pop("_has_pct", None)
        cpu = {"by_name": by_name, "system_pct": None, "nproc": os.cpu_count()}
        if sys_t and self._prev_sys:
            dk = sys_t["kernel"] - self._prev_sys["kernel"]
            du = sys_t["user"] - self._prev_sys["user"]
            di = sys_t["idle"] - self._prev_sys["idle"]
            tot = dk + du
            if tot > 0:
                cpu["system_pct"] = max(0.0, min(100.0, (1.0 - di / tot) * 100.0))
        self._prev_procs = procs
        self._prev_t = t_mono
        self._prev_sys = sys_t
        gpu = None
        if not self._gpu_disabled and self.nvidia_smi:
            try:
                g = _query_gpu(self.nvidia_smi, self.gpu_index, timeout=4.0)
                if g is None:
                    self._gpu_failures += 1
                    self.gpu_error = "nvidia-smi returned no parsable row for gpu index %s" % self.gpu_index
                else:
                    gpu = g
                    self._gpu_failures = 0
                    self.gpu_error = None
            except Exception as exc:
                self._gpu_failures += 1
                self.gpu_error = "%s: %s" % (type(exc).__name__, exc)
            if self._gpu_failures >= 3:
                self._gpu_disabled = True
        self.samples.append({"t_us": t_us, "cpu": cpu, "gpu": gpu})

    def stop(self):
        self._stop.set()
        if self._thread is not None:
            self._thread.join(timeout=max(3.0, self.interval_s * 3))
            self._thread = None
        return list(self.samples)


def _brief(s):
    if s is None:
        return None
    keys = ("n", "mean", "sd", "cv_pct", "min", "p50", "p90", "p99", "max")
    return {k: s.get(k) for k in keys}


def summarize_monitor(samples, t0_us=None, t1_us=None):
    """Restrict samples to [t0_us, t1_us] and summarise GPU/CPU/RSS."""
    samples = list(samples or [])
    sel = samples
    fallback = False
    if t0_us is not None and t1_us is not None:
        sel = [s for s in samples if s.get("t_us") is not None and t0_us <= s["t_us"] <= t1_us]
        if not sel and samples:
            sel = samples
            fallback = True
    out = {
        "samples": len(sel), "samples_all": len(samples),
        "window_us": [t0_us, t1_us], "fallback_to_all_samples": fallback,
        "gpu": None, "gpu_error": None, "gpu_available": False,
        "cpu": None,
    }
    if not sel:
        return out
    gpu_sel = [s["gpu"] for s in sel if s.get("gpu")]
    if gpu_sel:
        first = gpu_sel[-1]
        gpu = {
            "available": True, "name": first.get("name"), "index": first.get("index"),
            "driver": first.get("driver"), "samples": len(gpu_sel),
        }
        for field in ("util_pct", "mem_util_pct", "mem_used_mb", "mem_total_mb", "power_w",
                      "power_limit_w", "temp_c", "clock_graphics_mhz", "clock_mem_mhz"):
            vals = [g[field] for g in gpu_sel if g.get(field) is not None]
            gpu[field] = _brief(stats.summarize(vals)) if vals else None
        out["gpu"] = gpu
        out["gpu_available"] = True
    names = set()
    for s in sel:
        c = s.get("cpu") or {}
        names.update((c.get("by_name") or {}).keys())
    by_name = {}
    for name in sorted(names):
        pct = []
        rss = []
        for s in sel:
            slot = ((s.get("cpu") or {}).get("by_name") or {}).get(name)
            if not slot:
                continue
            if slot.get("pct") is not None:
                pct.append(float(slot["pct"]))
            if slot.get("rss_mb") is not None:
                rss.append(float(slot["rss_mb"]))
        by_name[name] = {
            "key": proc_key(name) if name != "host" else "host",
            "pct": _brief(stats.summarize(pct)), "rss_mb": _brief(stats.summarize(rss)),
            "samples_pct": len(pct), "samples_rss": len(rss),
        }
    def sum_series(field, which):
        """which: targets (non-host names) | host | all."""
        vals = []
        for s in sel:
            slotmap = ((s.get("cpu") or {}).get("by_name") or {})
            acc = 0.0
            got = False
            for k, slot in slotmap.items():
                if which == "targets" and k == "host":
                    continue
                if which == "host" and k != "host":
                    continue
                if slot.get(field) is None:
                    continue
                acc += float(slot[field])
                got = True
            if got:
                vals.append(acc)
        return vals

    cpu = {
        "by_name": by_name,
        "nproc": (sel[-1].get("cpu") or {}).get("nproc"),
        "targets_pct": _brief(stats.summarize(sum_series("pct", "targets"))),
        "host_pct": _brief(stats.summarize(sum_series("pct", "host"))),
        "all_pct": _brief(stats.summarize(sum_series("pct", "all"))),
        "rss_targets_mb": _brief(stats.summarize(sum_series("rss_mb", "targets"))),
        "rss_host_mb": _brief(stats.summarize(sum_series("rss_mb", "host"))),
        "rss_all_mb": _brief(stats.summarize(sum_series("rss_mb", "all"))),
        "system_pct": _brief(stats.summarize([s["cpu"]["system_pct"] for s in sel if (s.get("cpu") or {}).get("system_pct") is not None])),
    }
    out["cpu"] = cpu
    return out
