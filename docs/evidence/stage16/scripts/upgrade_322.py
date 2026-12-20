import json, os, sys, time, socket, subprocess, hashlib, shutil, ctypes, re, traceback
import datetime as dt

STAGE = r"D:\probe_test\stage16"
OUT = os.path.join(STAGE, "upgrade")
SETUP = r"D:\dsh projects\droid-extend\dist\DroidExtend-Setup-3.2.2.exe"
APP = r"D:\DroidExtend"
EXE = os.path.join(APP, "DroidExtend.exe")
EXPECT_EXE_SHA = "50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649"
EXPECT_EXE_SIZE = 5573632
EXPECT_APK_SHA = "4f679f7bb6b2f418d043636079bb4e5f244eaebb8cc7f451da2735fa2de26d99"
UNINST = r"HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{7C4E1A62-9D3B-4F58-9E21-5B7A0C3D6E14}_is1"
PS = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"
LOG = open(os.path.join(STAGE, "probe-upgrade.log"), "w", encoding="utf-8")
def say(*a):
    s = " ".join(str(x) for x in a)
    print(s, flush=True)
    LOG.write(s + "\n"); LOG.flush()

def admin_call(argv, cwd=STAGE, timeout=240):
    s = socket.create_connection(("127.0.0.1", 47123), timeout=10)
    req = json.dumps({"argv": argv, "cwd": cwd, "timeout": timeout}).encode("utf-8")
    s.sendall(req + b"\n")
    buf = b""
    while not buf.endswith(b"\n"):
        ch = s.recv(65536)
        if not ch: break
        buf += ch
    s.close()
    return json.loads(buf.decode("utf-8"))

def sha(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for c in iter(lambda: f.read(1 << 20), b""): h.update(c)
    return h.hexdigest()

def ps(cmd):
    r = subprocess.run([PS, "-NoProfile", "-Command", cmd], capture_output=True, text=True, encoding="mbcs", errors="replace")
    return r.stdout.strip()

def reg_state():
    out = ps("$k=Get-ItemProperty '" + UNINST + "'; Write-Output ($k.DisplayVersion+'|'+$k.InstallLocation+'|'+$k.'Inno Setup: App Path'+'|'+$k.'Inno Setup: Selected Tasks'+'|'+$k.'Inno Setup: Deselected Tasks')")
    return out

def lnk_args(path):
    out = ps("(New-Object -ComObject WScript.Shell).CreateShortcut('" + path + "').Arguments")
    return out

def top_dirs():
    res = {}
    for base in ["D:\\", "C:\\Users\\15530\\AppData\\Local\\Programs"]:
        try: res[base] = sorted(os.listdir(base))
        except Exception as e: res[base] = ["ERR:" + str(e)]
    return res

def icon_count(exe):
    try:
        sh = ctypes.windll.shell32
        n = sh.ExtractIconExW(exe, -1, None, None, 0)
        return int(n)
    except Exception:
        return -1

def version_of(exe):
    r = subprocess.run([exe, "--version"], capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=20)
    return (r.stdout or r.stderr).strip()

def procs():
    out = ps("Get-Process DroidExtend,consent -ErrorAction SilentlyContinue | ForEach-Object { $_.ProcessName + ':' + $_.Id }")
    return [x for x in out.splitlines() if x.strip()]

def find_window(title="DroidExtend"):
    u = ctypes.windll.user32
    res = []
    @ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)
    def cb(h, l):
        if u.IsWindowVisible(h):
            n = ctypes.create_unicode_buffer(256); u.GetWindowTextW(h, n, 256)
            if n.value == title: res.append(h)
        return True
    u.EnumWindows(cb, 0)
    return res[0] if res else 0

def win_rect(h):
    import ctypes.wintypes as wt
    rc = wt.RECT(); ctypes.windll.user32.GetWindowRect(h, ctypes.byref(rc))
    return [rc.left, rc.top, rc.right, rc.bottom]

def wait_for(fn, timeout, step=0.2):
    end = time.time() + timeout
    while time.time() < end:
        v = fn()
        if v: return v
        time.sleep(step)
    return None

def main():
    checks = {}
    t0 = time.time()
    os.makedirs(OUT, exist_ok=True)
    say("=== upgrade probe start", dt.datetime.now().strftime("%Y-%m-%d %H:%M:%S"))
    say("setup:", SETUP, os.path.getsize(SETUP), sha(SETUP))
    pre_reg = reg_state(); say("pre reg:", pre_reg)
    pre_lnk_args = lnk_args(r"C:\Users\Public\Desktop\DroidExtend.lnk"); say("pre lnk args:", repr(pre_lnk_args))
    pre_exe_sha = sha(EXE); pre_exe_size = os.path.getsize(EXE); pre_ver = version_of(EXE)
    pre_icons = icon_count(EXE); say("pre exe:", pre_exe_size, pre_exe_sha, pre_ver, "icons", pre_icons)
    pre_dirs = top_dirs()
    pre_procs = procs(); say("pre procs:", pre_procs)
    checks["pre_is_321"] = ("3.2.1" in pre_ver) and pre_exe_sha.startswith("8789a59d") and pre_exe_size == 5522944
    checks["pre_lnk_args_gui"] = "gui" in pre_lnk_args
    checks["pre_no_app_process"] = not any(p.startswith("DroidExtend:") for p in pre_procs)
    checks["setup_exists"] = os.path.isfile(SETUP)

    # silent upgrade via admin service
    t = time.time()
    r = admin_call([SETUP, "/SILENT", "/NORESTART"], cwd=STAGE, timeout=240)
    el = time.time() - t
    say("setup admin_call:", {k: r.get(k) for k in ("ok", "rc", "ms")}, "elapsed %.2fs" % el)
    with open(os.path.join(OUT, "setup-install.log"), "w", encoding="utf-8") as f:
        f.write(json.dumps(r, ensure_ascii=False, indent=2))
    checks["setup_rc_zero"] = bool(r.get("ok")) and r.get("rc") in (0, 3010)
    checks["setup_fast"] = el < 60

    post_reg = reg_state(); say("post reg:", post_reg)
    post_lnk_args = lnk_args(r"C:\Users\Public\Desktop\DroidExtend.lnk"); say("post lnk args:", repr(post_lnk_args))
    post_exe_sha = sha(EXE); post_exe_size = os.path.getsize(EXE); post_ver = version_of(EXE); post_icons = icon_count(EXE)
    say("post exe:", post_exe_size, post_exe_sha, post_ver, "icons", post_icons)
    post_dirs = top_dirs()
    try:
        with open(os.path.join(OUT, "data"), "w"): pass
    except Exception: pass
    checks["reg_version_322"] = post_reg.startswith("3.2.2|")
    checks["install_location_unchanged"] = ("|D:\\DroidExtend\\|" in post_reg) or ("|D:\DroidExtend\|" in post_reg) or ("D:\DroidExtend\|" in post_reg)
    checks["app_path_unchanged"] = "D:\\DroidExtend" in post_reg or "D:\DroidExtend" in post_reg
    checks["exe_is_322"] = post_exe_sha == EXPECT_EXE_SHA and post_exe_size == EXPECT_EXE_SIZE
    checks["exe_version_322"] = "3.2.2" in post_ver
    checks["exe_has_icon"] = post_icons >= 1
    checks["post_lnk_args_gui"] = "gui" in post_lnk_args
    apk = os.path.join(APP, "dist", "DroidExtend.apk")
    checks["installed_apk_is_322"] = os.path.isfile(apk) and sha(apk) == EXPECT_APK_SHA
    new_dirs = {}
    for base in pre_dirs:
        added = [d for d in post_dirs.get(base, []) if d not in pre_dirs[base]]
        if added: new_dirs[base] = added
    say("new top-level dirs:", new_dirs)
    checks["no_new_install_dir"] = (new_dirs == {})
    checks["no_reg_deselected_task"] = "desktopicon" not in post_reg.split("|")[-1]

    # launch 3.2.2 from installed location with isolated test data-dir, non-admin, smoke
    data = os.path.join(OUT, "smoke-data")
    if os.path.isdir(data): shutil.rmtree(data)
    os.makedirs(data)
    with open(os.path.join(data, "settings.json"), "w", encoding="utf-8") as f:
        json.dump({"mode": "mirror", "fps": 60, "resolution": "1920x1080", "codec": "h264_nvenc", "bitrate_mbps": 40,
                   "close_action": "quit", "auto_stream": False, "check_updates": False, "check_prerelease": False,
                   "notify": False, "notify_update": False, "tray_on_close": False, "privacy_accepted": 1, "language": "zh", "log_verbose": False}, f, ensure_ascii=False, indent=2)
    env = dict(os.environ); env.pop("DX_NO_ELEVATE", None)
    t = time.time()
    p = subprocess.Popen([EXE, "--no-elevate", "--data-dir", data], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    hwnd = wait_for(lambda: find_window("DroidExtend"), 25)
    say("launched pid", p.pid, "hwnd", hwnd, "in %.2fs" % (time.time() - t))
    checks["app_window_appeared"] = bool(hwnd)
    logp = os.path.join(data, "DroidExtend.log")
    def has(needle, timeout=15):
        end = time.time() + timeout
        while time.time() < end:
            try:
                if needle in open(logp, encoding="utf-8", errors="replace").read(): return True
            except Exception: pass
            time.sleep(0.2)
        return False
    checks["app_log_version_322"] = has("DroidExtend v3.2.2 启动", 15)
    time.sleep(1.5)
    if hwnd:
        ctypes.windll.user32.PostMessageW(hwnd, 0x0010, 0, 0)
    try:
        rc = p.wait(timeout=20)
    except subprocess.TimeoutExpired:
        p.kill(); rc = -99
    say("smoke exit", rc, "in %.2fs" % (time.time() - t))
    checks["smoke_exit_zero"] = rc == 0
    checks["smoke_clean_shutdown"] = has("收尾完成，退出。", 5)
    out = {"ok": all(checks.values()), "checks": checks, "started": dt.datetime.now().strftime("%Y-%m-%d %H:%M:%S"),
           "setup": {"path": SETUP, "size": os.path.getsize(SETUP), "sha256": sha(SETUP)},
           "pre": {"reg": pre_reg, "lnk_args": pre_lnk_args, "exe_sha": pre_exe_sha, "exe_size": pre_exe_size, "version": pre_ver, "icons": pre_icons},
           "post": {"reg": post_reg, "lnk_args": post_lnk_args, "exe_sha": post_exe_sha, "exe_size": post_exe_size, "version": post_ver, "icons": post_icons, "apk_sha": sha(apk) if os.path.isfile(apk) else ""},
           "new_dirs": new_dirs, "duration_s": round(time.time() - t0, 2)}
    with open(os.path.join(OUT, "result.json"), "w", encoding="utf-8") as f: json.dump(out, f, ensure_ascii=False, indent=2)
    say("RESULT", out["ok"], sum(1 for v in checks.values() if v), "/", len(checks), "failed:", [k for k, v in checks.items() if not v])

if __name__ == "__main__":
    try:
        main()
    except Exception:
        say("EXC", traceback.format_exc())
        sys.exit(1)
