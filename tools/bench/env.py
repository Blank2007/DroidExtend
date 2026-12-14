"""Environment, hash, device, display and permission collection for P0/P1/P2.

The collector is deliberately read-only: it never changes display topology,
installs APKs, starts streams, or writes into the repository.  When run
non-elevated some queries (VDD status) still work read-only; elevation
requirements are recorded in ``permissions``.  The output is plain JSON so a
baseline report can be audited against a later run.
"""
from __future__ import annotations

import datetime as _dt
import hashlib
import json
import os
import platform
import re
import shutil
import socket
import subprocess
import sys
import time
import uuid

COLLECTOR_VERSION = "1.0"
SCHEMA = "droidextend.bench.env/1"

ARTIFACT_RELPATHS = [
    "DroidExtend.exe",
    "dist/DroidExtend.apk",
    "tools/native/DroidCapture.exe",
    "tools/ffmpeg/bin/ffmpeg.exe",
    "tools/platform-tools/adb.exe",
    "host/session.py", "host/capture.py", "host/server.py", "host/adb.py",
    "host/vdd.py", "host/win_display.py", "host/apkver.py", "host/version.py",
    "host/webui/main.py",
    "android/src/com/droidextend/VideoDecoder.java",
    "android/src/com/droidextend/StreamClient.java",
    "tools/native/DroidCapture.cpp",
]


class EnvError(RuntimeError):
    pass


def iso_now(ts=None):
    if ts is None:
        ts = time.time()
    return _dt.datetime.fromtimestamp(ts).astimezone().isoformat(timespec="milliseconds")


def sha256_file(path):
    h = hashlib.sha256()
    try:
        with open(path, "rb") as f:
            for chunk in iter(lambda: f.read(1 << 20), b""):
                h.update(chunk)
    except OSError:
        return None
    return h.hexdigest()


def write_json(path, obj):
    """Write UTF-8 JSON atomically enough for reports (temp file + replace)."""
    d = os.path.dirname(os.path.abspath(path))
    if d:
        os.makedirs(d, exist_ok=True)
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8", newline="\n") as f:
        json.dump(obj, f, ensure_ascii=False, indent=2, sort_keys=False)
        f.write("\n")
    os.replace(tmp, path)
    return path


def validate_output_dir(out_dir, repo):
    """Resolve and create the output directory; it must be outside the repo.

    Refusing paths inside the repository keeps raw samples and multi-hundred-MB
    logcat captures out of git and out of the workspace sandbox (see AGENTS.md:
    executables/installers should not run from inside the workspace).
    """
    if not out_dir:
        raise EnvError("out dir is required and must be outside the repository")
    out_abs = os.path.abspath(os.path.expanduser(out_dir))
    repo_abs = os.path.abspath(repo)
    try:
        common = os.path.commonpath([os.path.normcase(out_abs), os.path.normcase(repo_abs)])
    except ValueError:
        common = None
    if common is not None and os.path.normcase(common) == os.path.normcase(repo_abs):
        raise EnvError("refusing to write benchmark output inside the repository: %s" % out_abs)
    os.makedirs(out_abs, exist_ok=True)
    return out_abs


def _no_window():
    if os.name == "nt":
        return getattr(subprocess, "CREATE_NO_WINDOW", 0)
    return 0


def run_cmd(argv, cwd=None, timeout=30, env=None):
    """Run a helper command, never raising; returns rc/out/err/ms."""
    t0 = time.time()
    try:
        p = subprocess.run(argv, cwd=cwd, capture_output=True, text=True,
                           encoding="utf-8", errors="replace", timeout=timeout,
                           env=env, creationflags=_no_window())
        return {"argv": list(argv), "rc": p.returncode, "out": p.stdout,
                "err": p.stderr, "ms": int((time.time() - t0) * 1000)}
    except FileNotFoundError:
        return {"argv": list(argv), "rc": -2, "out": "",
                "err": "not found: %s" % argv[0], "ms": int((time.time() - t0) * 1000)}
    except subprocess.TimeoutExpired as e:
        return {"argv": list(argv), "rc": -1, "out": "",
                "err": "timeout after %ss" % timeout, "ms": int((time.time() - t0) * 1000)}
    except Exception as e:  # noqa: BLE001 - collector must stay alive
        return {"argv": list(argv), "rc": -1, "out": "",
                "err": "%s: %s" % (type(e).__name__, e), "ms": int((time.time() - t0) * 1000)}


def is_admin():
    """Is the *current* process elevated?  Independent of the target host."""
    if os.name != "nt":
        return False
    try:
        import ctypes
        return bool(ctypes.windll.shell32.IsUserAnAdmin())
    except Exception:
        return False


# ------------------------------------------------------------ admin service

def admin_service_call(port, payload, timeout=10.0, host="127.0.0.1"):
    """One newline-delimited JSON request to D:/probe_test/admin_service.py."""
    t0 = time.time()
    s = None
    try:
        s = socket.create_connection((host, int(port)), timeout=timeout)
        s.settimeout(timeout)
        s.sendall((json.dumps(payload) + "\n").encode("utf-8"))
        buf = b""
        while not buf.endswith(b"\n"):
            chunk = s.recv(65536)
            if not chunk:
                break
            buf += chunk
        if not buf.strip():
            return {"ok": False, "error": "empty response from admin service",
                    "ms": int((time.time() - t0) * 1000)}
        resp = json.loads(buf.decode("utf-8", "replace"))
        if isinstance(resp, dict):
            resp["client_ms"] = int((time.time() - t0) * 1000)
        return resp
    except Exception as e:  # noqa: BLE001
        return {"ok": False, "error": "%s: %s" % (type(e).__name__, e),
                "ms": int((time.time() - t0) * 1000)}
    finally:
        try:
            if s is not None:
                s.close()
        except Exception:
            pass


def admin_service_ping(port, timeout=3.0):
    """Ping the elevation service; never raises."""
    t0 = time.time()
    if not port:
        return {"configured": False, "ok": False, "admin": False,
                "error": "no --admin-port configured", "ms": 0}
    resp = admin_service_call(port, {"ping": 1}, timeout=timeout)
    out = dict(resp) if isinstance(resp, dict) else {"ok": False}
    out["configured"] = True
    out["port"] = int(port)
    out.setdefault("ms", int((time.time() - t0) * 1000))
    if out.get("ok") and not out.get("admin"):
        out["ok"] = False
        out["error"] = "admin service responded but is not elevated (admin=False)"
    return out


def admin_service_run(port, argv, cwd, timeout=300, shell=False, connect_timeout=None):
    """Ask the elevation service to run argv and return its response dict."""
    if connect_timeout is None:
        connect_timeout = float(timeout) + 60.0
    req = {"argv": list(argv), "cwd": cwd, "timeout": float(timeout),
           "shell": bool(shell)}
    return admin_service_call(port, req, timeout=connect_timeout)


# ------------------------------------------------------------------- repo

def read_app_version(repo):
    try:
        with open(os.path.join(repo, "host", "version.py"), "r", encoding="utf-8",
                  errors="replace") as f:
            text = f.read()
        m = re.search(r"APP_VERSION\s*=\s*[\"\']([^\"\']+)[\"\']", text)
        return m.group(1) if m else None
    except OSError:
        return None


def _find_java(repo, basename):
    direct = os.path.join(repo, "android", "src", "com", "droidextend", basename)
    if os.path.isfile(direct):
        return direct
    for root, _dirs, files in os.walk(os.path.join(repo, "android")):
        if basename in files:
            return os.path.join(root, basename)
    return None


def collect_artifacts(repo):
    repo = os.path.abspath(repo)
    rows = []
    seen = set()
    for rel in ARTIFACT_RELPATHS:
        path = os.path.join(repo, rel.replace("/", os.sep))
        if not os.path.isfile(path) and rel.endswith(".java"):
            alt = _find_java(repo, os.path.basename(rel))
            if alt:
                path = alt
        if path in seen:
            continue
        seen.add(path)
        row = {"path": path, "relpath": os.path.relpath(path, repo).replace("\\", "/"),
               "exists": os.path.isfile(path)}
        if row["exists"]:
            st = os.stat(path)
            row.update({"size": st.st_size, "mtime": iso_now(st.st_mtime),
                        "sha256": sha256_file(path)})
        rows.append(row)
    return rows


def read_apk_info(repo, apk_path=None):
    """Version/size/hash of the APK that P0 will install (target repo copy)."""
    repo = os.path.abspath(repo)
    path = os.path.abspath(apk_path) if apk_path else os.path.join(repo, "dist", "DroidExtend.apk")
    out = {"path": path, "exists": os.path.isfile(path), "size": None,
           "sha256": None, "version_code": None, "version_name": None,
           "app_version_file": read_app_version(repo)}
    if not out["exists"]:
        return out
    st = os.stat(path)
    out["size"] = st.st_size
    out["sha256"] = sha256_file(path)
    try:
        host_dir = os.path.join(repo, "host")
        if host_dir not in sys.path:
            sys.path.insert(0, host_dir)
        import apkver
        code, name = apkver.read_apk_version(path)
        out["version_code"] = int(code) if code is not None else None
        out["version_name"] = name
    except Exception as e:  # noqa: BLE001
        out["apkver_error"] = "%s: %s" % (type(e).__name__, e)
    return out


def collect_git(repo):
    git = os.environ.get("GIT_EXE") or shutil.which("git")
    out = {"available": bool(git), "git": git, "head": None, "branch": None,
           "dirty": None, "status_short": None, "is_worktree_repo": None,
           "error": None}
    if not git:
        out["error"] = "git executable not found (set GIT_EXE)"
        return out
    r = run_cmd([git, "-C", os.path.abspath(repo), "rev-parse", "--is-inside-work-tree"], timeout=10)
    if r["rc"] != 0:
        out["is_worktree_repo"] = False
        out["error"] = (r["err"] or r["out"]).strip()[:400]
        return out
    out["is_worktree_repo"] = r["out"].strip() == "true"
    head = run_cmd([git, "-C", os.path.abspath(repo), "rev-parse", "HEAD"], timeout=10)
    out["head"] = head["out"].strip() if head["rc"] == 0 else None
    br = run_cmd([git, "-C", os.path.abspath(repo), "rev-parse", "--abbrev-ref", "HEAD"], timeout=10)
    out["branch"] = br["out"].strip() if br["rc"] == 0 else None
    st = run_cmd([git, "-C", os.path.abspath(repo), "status", "--porcelain"], timeout=15)
    if st["rc"] == 0:
        lines = [ln for ln in st["out"].splitlines() if ln.strip()]
        out["dirty"] = bool(lines)
        out["status_short"] = lines[:80]
    return out


# ------------------------------------------------------------------ OS / GPU

def collect_os_info():
    info = {
        "platform": platform.platform(),
        "system": platform.system(), "release": platform.release(),
        "version": platform.version(), "machine": platform.machine(),
        "processor": platform.processor(),
        "cpu_count": os.cpu_count(),
        "hostname": socket.gethostname(), "user": os.environ.get("USERNAME") or os.environ.get("USER"),
        "timezone": str(_dt.datetime.now().astimezone().tzinfo),
        "utc_offset": _dt.datetime.now().astimezone().strftime("%z"),
        "python": sys.version.replace("\n", " "),
        "python_executable": sys.executable,
        "cwd": os.getcwd(),
    }
    # active power scheme (affects CPU/GPU clocks); read-only query
    pp = run_cmd(["powercfg", "/getactivescheme"], timeout=10) if os.name == "nt" else None
    if pp is not None:
        info["power_plan"] = pp["out"].strip() if pp["rc"] == 0 else None
    # GPU: prefer nvidia-smi, fall back to CIM (read-only)
    gpus = []
    smi = shutil.which("nvidia-smi") or r"C:\Windows\System32\nvidia-smi.exe"
    if smi and os.path.isfile(smi):
        r = run_cmd([smi, "--query-gpu=name,driver_version,memory.total",
                     "--format=csv,noheader"], timeout=15)
        if r["rc"] == 0:
            for ln in r["out"].splitlines():
                parts = [p.strip() for p in ln.split(",")]
                if parts and parts[0]:
                    gpus.append({"name": parts[0],
                                 "driver": parts[1] if len(parts) > 1 else None,
                                 "memory": parts[2] if len(parts) > 2 else None,
                                 "source": "nvidia-smi"})
    if not gpus and os.name == "nt":
        r = run_cmd(["powershell", "-NoProfile", "-Command",
                     "Get-CimInstance Win32_VideoController | Select-Object Name,DriverVersion,AdapterRAM | ConvertTo-Json -Compress"],
                    timeout=20)
        if r["rc"] == 0 and r["out"].strip():
            try:
                data = json.loads(r["out"])
                if isinstance(data, dict):
                    data = [data]
                for g in data or []:
                    gpus.append({"name": g.get("Name"), "driver": g.get("DriverVersion"),
                                 "memory": g.get("AdapterRAM"), "source": "cim"})
            except Exception:
                pass
    info["gpus"] = gpus
    return info


# --------------------------------------------------------------------- adb

def adb_path(repo):
    cand = os.path.join(os.path.abspath(repo), "tools", "platform-tools",
                        "adb.exe" if os.name == "nt" else "adb")
    if os.path.isfile(cand):
        return cand
    return shutil.which("adb") or "adb"


def _normalize_model(value):
    return re.sub(r"[\s_\-]+", "", (value or "")).lower()


def _is_emulator(dev):
    serial = (dev.get("serial") or "").lower()
    model = (dev.get("model") or "").lower()
    product = (dev.get("product") or "").lower()
    return (serial.startswith("emulator-") or serial.startswith("localhost:")
            or "emulator" in model or "sdk_gphone" in model
            or "sdk_gphone" in product or product.startswith("a52xq"))


def collect_adb_devices(repo):
    adb = adb_path(repo)
    r = run_cmd([adb, "devices", "-l"], timeout=20)
    devices = []
    for ln in (r["out"] or "").splitlines():
        ln = ln.strip()
        if not ln or ln.startswith("List of devices") or ln.startswith("*"):
            continue
        parts = ln.split()
        if len(parts) < 2:
            continue
        serial, state = parts[0], parts[1]
        attrs = {}
        for p in parts[2:]:
            if ":" in p:
                k, v = p.split(":", 1)
                attrs[k] = v
        devices.append({
            "serial": serial, "state": state,
            "model": attrs.get("model"), "product": attrs.get("product"),
            "device": attrs.get("device"), "transport_id": attrs.get("transport_id"),
            "emulator_like": _is_emulator({"serial": serial, "model": attrs.get("model"),
                                            "product": attrs.get("product")}),
            "raw": ln,
        })
    return {"adb": adb, "rc": r["rc"], "err": r["err"], "devices": devices,
            "raw": r["out"]}


def select_device(devices, serial=None, model="24091RPADC", allow_emulator=False):
    """Pick the benchmark phone, never silently choosing an emulator."""
    online = [d for d in devices if d.get("state") == "device"]
    online_desc = [{"serial": d["serial"], "model": d.get("model"), "state": d["state"]} for d in online]
    if serial:
        hit = [d for d in online if d["serial"] == serial]
        if not hit:
            raise EnvError("requested --serial %r is not an online adb device; online=%s"
                           % (serial, online_desc))
        dev = hit[0]
        if _is_emulator(dev) and not allow_emulator:
            raise EnvError("refusing emulator device %r (%s); pass --allow-emulator only for a deliberate test"
                           % (dev["serial"], dev.get("model")))
        return {"serial": dev["serial"], "model": dev.get("model"),
                "product": dev.get("product"), "device": dev.get("device"),
                "selection": "explicit --serial", "allow_emulator": bool(allow_emulator)}
    cands = [d for d in online if (allow_emulator or not _is_emulator(d))]
    if model:
        want = _normalize_model(model)
        matched = [d for d in cands if _normalize_model(d.get("model")) == want]
        if matched:
            cands = matched
        else:
            raise EnvError("no online adb device matches --model %r; online=%s"
                           % (model, online_desc))
    if not cands:
        raise EnvError("no usable phone found (model=%r); online=%s" % (model, online_desc))
    if len(cands) > 1:
        raise EnvError("multiple adb devices match model %r: %s; pass --serial explicitly"
                       % (model, [d["serial"] for d in cands]))
    dev = cands[0]
    return {"serial": dev["serial"], "model": dev.get("model"),
            "product": dev.get("product"), "device": dev.get("device"),
            "selection": "model match %r (no emulator)" % model,
            "allow_emulator": bool(allow_emulator)}


def collect_phone_props(repo, serial, adb=None):
    adb = adb or adb_path(repo)
    r = run_cmd([adb, "-s", serial, "shell", "getprop"], timeout=25)
    props = {}
    want = ("ro.product.manufacturer", "ro.product.model", "ro.product.brand",
            "ro.product.device", "ro.product.name", "ro.build.version.release",
            "ro.build.version.sdk", "ro.build.display.id", "ro.build.version.harmonyos",
            "ro.build.version.emui", "ro.boot.hardware", "ro.serialno")
    for ln in (r["out"] or "").splitlines():
        m = re.match(r"\[(.+?)\]\s*:\s*\[(.*?)\]", ln.strip())
        if m and m.group(1) in want and m.group(2):
            props[m.group(1)] = m.group(2)
    # screen size via wm size as a fallback / cross-check for swipe coords
    size = run_cmd([adb, "-s", serial, "shell", "wm", "size"], timeout=15)
    return {"serial": serial, "adb_rc": r["rc"], "props": props,
            "wm_size_raw": (size["out"] or "").strip() or None}


# ----------------------------------------------------------------- display

def _ensure_host_on_path(repo):
    host_dir = os.path.join(os.path.abspath(repo), "host")
    if host_dir not in sys.path:
        sys.path.insert(0, host_dir)
    return host_dir


def _current_dpi_awareness():
    """Describe the DPI awareness already in effect for this process.

    SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2) fails once awareness
    has been set, so calling host.win_display.set_dpi_aware() a second time
    (after the runner set awareness at start-up) can report "none".  Querying
    the thread context keeps env.json truthful.
    """
    if os.name != "nt":
        return None
    try:
        import ctypes
        u = ctypes.windll.user32
        u.GetThreadDpiAwarenessContext.restype = ctypes.c_void_p
        ctx = u.GetThreadDpiAwarenessContext()
        try:
            u.AreDpiAwarenessContextsEqual.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
            u.AreDpiAwarenessContextsEqual.restype = ctypes.c_int
            if u.AreDpiAwarenessContextsEqual(ctx, ctypes.c_void_p(-4)):
                return "per-monitor-v2"
        except Exception:
            pass
        u.GetAwarenessFromDpiAwarenessContext.argtypes = [ctypes.c_void_p]
        u.GetAwarenessFromDpiAwarenessContext.restype = ctypes.c_int
        aw = int(u.GetAwarenessFromDpiAwarenessContext(ctx))
        return {0: "unaware", 1: "system", 2: "per-monitor"}.get(aw, "unknown")
    except Exception:
        return None


def collect_display(repo, include_vdd=True):
    """Read current monitors, DPI awareness and VDD status without changing anything."""
    repo = os.path.abspath(repo)
    _ensure_host_on_path(repo)
    out = {"monitors": None, "bounds": None, "dpi_aware": None, "vdd": None,
           "vdd_declared": None, "vdd_settings_path": None, "errors": []}
    try:
        import win_display
        out["dpi_aware"] = win_display.set_dpi_aware()
        # Once awareness is already set, set_dpi_aware()'s fallback reports
        # "system" even though the process is per-monitor-v2; trust the
        # queried thread context whenever it is available.
        _actual = _current_dpi_awareness()
        if _actual:
            out["dpi_aware"] = _actual
        mons = win_display.live_monitors()
        out["monitors"] = mons
        out["bounds"] = win_display.desktop_bounds()
    except Exception as e:  # noqa: BLE001
        out["errors"].append("win_display: %s: %s" % (type(e).__name__, e))
    if include_vdd:
        try:
            import vdd
            out["vdd_settings_path"] = vdd.settings_path()
            try:
                sizes, rates = vdd.declared_modes()
                out["vdd_declared"] = {
                    "sizes": sizes, "rates": rates,
                    "mode_count": (len(sizes) * max(1, len(rates))) if sizes is not None and rates is not None else None,
                }
            except Exception as e:  # noqa: BLE001
                out["errors"].append("vdd.declared_modes: %s: %s" % (type(e).__name__, e))
            st = vdd.status()
            try:
                json.dumps(st)
                out["vdd"] = st
            except Exception:
                out["vdd"] = {"repr": repr(st)}
        except Exception as e:  # noqa: BLE001
            out["errors"].append("vdd: %s: %s" % (type(e).__name__, e))
    return out


# --------------------------------------------------------------- top-level

def collect_env(repo, out_dir=None, serial=None, model="24091RPADC",
                allow_emulator=False, apk_path=None, admin_port=None,
                devices=None, phone=None, linkspeed=None, apk=None,
                include_vdd=True, include_adb=True, notes=None):
    """Collect a full, JSON-serialisable environment snapshot.

    ``devices``/``phone``/``linkspeed``/``apk`` may be supplied by the caller
    (p0 already has them); otherwise they are collected here.  No function
    in this module changes display topology, installs packages or starts
    capture.
    """
    repo = os.path.abspath(repo)
    t_epoch = time.time()
    env = {
        "schema": SCHEMA,
        "collector_version": COLLECTOR_VERSION,
        "run_id": uuid.uuid4().hex[:12],
        "collected_at": iso_now(t_epoch),
        "collected_at_epoch": t_epoch,
        "repo": {"path": repo, "app_version": read_app_version(repo),
                 "git": collect_git(repo)},
        "os": collect_os_info(),
        "permissions": {
            "is_admin": is_admin(),
            "admin_service": admin_service_ping(admin_port) if admin_port else {
                "configured": False, "ok": False, "admin": False},
        },
        "device": {"selection": None, "devices": None, "phone": phone,
                   "linkspeed": linkspeed, "serial": None, "model": model},
        "display": collect_display(repo, include_vdd=include_vdd),
        "apk": apk if apk is not None else read_apk_info(repo, apk_path),
        "artifacts": collect_artifacts(repo),
        "cwd": os.getcwd(),
        "out_dir": os.path.abspath(out_dir) if out_dir else None,
        "notes": list(notes or []),
        "warnings": [],
    }
    if out_dir:
        env["out_dir"] = os.path.abspath(out_dir)
    if include_adb:
        try:
            devs = devices if devices is not None else collect_adb_devices(repo)
            env["device"]["devices"] = devs
            if devs.get("rc", 0) != 0:
                env["warnings"].append("adb devices -l failed: %s" % (devs.get("err") or "").strip()[:300])
            try:
                sel = select_device(devs.get("devices") or [], serial=serial, model=model,
                                    allow_emulator=allow_emulator)
                env["device"]["selection"] = sel
                env["device"]["serial"] = sel["serial"]
                if env["device"].get("phone") is None:
                    env["device"]["phone"] = collect_phone_props(repo, sel["serial"], adb=devs.get("adb"))
            except EnvError as e:
                env["device"]["selection"] = {"error": str(e)}
                env["warnings"].append("device selection: %s" % e)
        except Exception as e:  # noqa: BLE001
            env["warnings"].append("adb collection: %s: %s" % (type(e).__name__, e))
    disp = env.get("display") or {}
    for k in ("errors",):
        for e in disp.get(k) or []:
            env["warnings"].append("display: %s" % e)
    if not env.get("apk", {}).get("exists"):
        env["warnings"].append("APK missing: %s" % env.get("apk", {}).get("path"))
    return env


def env_short_summary(env):
    """One-screen digest printed by p0 preflight and the final report."""
    env = env or {}
    dev = env.get("device") or {}
    disp = env.get("display") or {}
    sel = dev.get("selection") or {}
    vdd = disp.get("vdd") or {}
    apk = env.get("apk") or {}
    return {
        "repo": (env.get("repo") or {}).get("path"),
        "app_version": (env.get("repo") or {}).get("app_version"),
        "serial": dev.get("serial"),
        "device_model": sel.get("model"),
        "device_selection": sel.get("selection") or sel.get("error"),
        "is_admin": (env.get("permissions") or {}).get("is_admin"),
        "admin_service": (env.get("permissions") or {}).get("admin_service"),
        "vdd_state": vdd.get("state"), "vdd_admin": vdd.get("admin"),
        "vdd_declared_modes": (disp.get("vdd_declared") or {}).get("mode_count"),
        "monitors": [{"name": m.get("name"), "left": m.get("left"), "top": m.get("top"),
                      "right": m.get("right"), "bottom": m.get("bottom"),
                      "width": m.get("width") or ((m.get("right", 0) - m.get("left", 0)) if m.get("right") is not None else None),
                      "height": m.get("height") or ((m.get("bottom", 0) - m.get("top", 0)) if m.get("bottom") is not None else None),
                      "primary": m.get("primary")} for m in (disp.get("monitors") or [])],
        "apk": {"path": apk.get("path"), "exists": apk.get("exists"),
                "size": apk.get("size"), "version_code": apk.get("version_code"),
                "version_name": apk.get("version_name")},
        "warnings": env.get("warnings") or [],
    }


if __name__ == "__main__":
    import argparse
    ap = argparse.ArgumentParser(description="Collect benchmark environment snapshot (read-only)")
    ap.add_argument("--repo", default=os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
    ap.add_argument("--serial", default=None)
    ap.add_argument("--model", default="24091RPADC")
    ap.add_argument("--allow-emulator", action="store_true")
    ap.add_argument("--admin-port", type=int, default=None)
    ap.add_argument("--out", default=None, help="write env.json here (optional; must be outside repo)")
    args = ap.parse_args()
    env = collect_env(args.repo, out_dir=args.out, serial=args.serial, model=args.model,
                      allow_emulator=args.allow_emulator, admin_port=args.admin_port)
    if args.out:
        write_json(os.path.join(validate_output_dir(args.out, args.repo), "env.json"), env)
    print(json.dumps(env_short_summary(env), ensure_ascii=False, indent=2))
