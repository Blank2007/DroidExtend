"""Entry point of the pywebview shell.

Run it with pythonw.exe (no console) exactly like the old app.py; the only
difference is that the window is a WebView2 page with no system frame, and the
window behaviour comes from window.py.
"""
import ctypes
import os
import shutil
import sys
import threading
import time


def _program_dir():
    """The folder the program runs from: the exe's folder, or the repo root.

    Everything written at run time belongs in here so that an uninstall can
    take it away again -- that is why the installer puts {app} under
    %LOCALAPPDATA%\\Programs instead of Program Files.  Frozen, the program
    folder is the exe's; during development it is the repository root, the
    same folder paths.ROOT picks (host\\webui's grandparent).  Keep this free
    of other imports: _boot_log() calls it before anything else is set up.
    """
    if getattr(sys, "frozen", False):
        return os.path.dirname(os.path.abspath(sys.executable))
    # host\webui\main.py -> host\webui -> host -> the repository root, which
    # is what paths.ROOT is for a source checkout (host\paths.py).
    return os.path.dirname(os.path.dirname(
        os.path.dirname(os.path.abspath(__file__))))


def _boot_log_paths():
    """Where the boot log may go, best first: {app}\\logs, then %TEMP%."""
    yield os.path.join(_program_dir(), "logs", "boot.log")
    yield os.path.join(os.environ.get("TEMP") or os.path.expanduser("~"),
                       "DroidExtend-boot.log")


def _boot_log():
    """Keep a traceback somewhere findable: a windowed build has no console.

    The log goes into the program folder's logs\\ subfolder -- the frozen
    build writes next to its exe, a source checkout into the repository root
    (host\\webui's grandparent) -- so it is removed with the install.
    %TEMP% is only the fallback for a folder that cannot be written (a
    per-machine install nobody elevated), which is also the kind of failure
    this log exists to explain.
    """
    f = None
    path = ""
    for path in _boot_log_paths():
        try:
            folder = os.path.dirname(path)
            if folder:
                os.makedirs(folder, exist_ok=True)
            f = open(path, "w", encoding="utf-8", buffering=1)
            break
        except (OSError, PermissionError):
            f = None
    if f is None:
        return None
    try:
        f.write("DroidExtend boot: %s\n" % sys.executable)
        f.write("boot log: %s\n" % (path,))
        f.flush()
    except Exception:
        return None
    # A windowed build starts with no stdout/stderr handles at all, and the
    # CLR and WebView2 both write to them; point them at the log file.
    try:
        os.dup2(f.fileno(), 1)
        os.dup2(f.fileno(), 2)
    except Exception:
        pass
    sys.stdout = sys.stderr = f

    def hook(kind, value, tb):
        import traceback
        f.write("".join(traceback.format_exception(kind, value, tb)))
        f.flush()
        raise SystemExit(1)

    sys.excepthook = hook
    return f


_BOOT = _boot_log()


def _trace(msg):
    if _BOOT is not None:
        try:
            _BOOT.write("%s\n" % (msg,))
        except Exception:
            pass

HERE = os.path.dirname(os.path.abspath(__file__))
HOST = os.path.dirname(HERE)
if HOST not in sys.path:
    sys.path.insert(0, HOST)
if HERE not in sys.path:
    sys.path.insert(0, HERE)

import window as fx                                                        # noqa: E402

_trace("window imported")
fx.dpi_aware()
_trace("dpi aware")
if "--fix-display" in sys.argv:
    # The repair shortcut.  Deliberately before the CLR and WebView2 are
    # touched: this has to work on a machine whose UI cannot start, because a
    # start-up is exactly what left the desktop in extend mode onto a virtual
    # screen nothing is streaming to (issue #6).  It ends with a message box,
    # since a shortcut has no console to print to.
    try:
        import repair
        sys.exit(repair.fix_display())
    except SystemExit:
        raise
    except Exception as _exc:
        _trace("repair failed %r" % (_exc,))
        sys.exit(1)


def _short_path(path):
    """The 8.3 short form of an existing path, or "" when there is none.

    GetShortPathNameW cannot shorten a component that does not exist yet, so
    the caller has to create the folder first; and it returns the long path
    unchanged when 8.3 name generation is off for the volume, which is why the
    result is checked for a space instead of trusted.
    """
    try:
        buf = ctypes.create_unicode_buffer(1024)
        n = ctypes.windll.kernel32.GetShortPathNameW(str(path), buf,
                                                     len(buf))
        if 0 < n < len(buf):
            short = buf.value
            if short and " " not in short:
                return short
    except Exception:
        pass
    return ""


def _no_space_dir():
    """A writable folder whose path has no spaces; "" when there is none.

    The .NET loader fails on an assembly path containing a space, so
    _clr_assembly_dir() and _fix_webview_dlls() copy what they need into this
    folder.  Preferred is {app}\\_runtime\\clr, so the copies sit inside the
    install folder and the uninstaller removes them; the path there can still
    contain a space ("D:\\dsh projects\\...", "C:\\Program Files\\..."), so it
    is returned in its 8.3 short form.  %LOCALAPPDATA% and friends are the
    fallback for a folder that cannot be written or cannot be shortened.
    """
    local = os.path.join(_program_dir(), "_runtime", "clr")
    try:
        os.makedirs(local, exist_ok=True)
        short = _short_path(local)
        if short:
            return short
        _trace("no 8.3 name for %s" % (local,))
    except (OSError, PermissionError) as exc:
        _trace("program dir clr unavailable %r" % (exc,))
    for key in ("LOCALAPPDATA", "APPDATA", "PROGRAMDATA", "TEMP"):
        base = os.environ.get(key)
        if base and " " not in base:
            folder = os.path.join(base, "DroidExtend", "clr")
            try:
                os.makedirs(folder, exist_ok=True)
            except OSError:
                continue
            return folder
    return ""


def _clr_assembly_dir(pythonnet_path):
    """Folder pythonnet should treat as home, so the CLR can load its runtime.

    clr_loader hands Python.Runtime.dll's path to .NET Framework and the load
    fails when that path contains a space (8.3 aliases do not help; .NET
    normalises them back).  So when the build sits under "D:\\dsh projects\\..."
    or the installer's "C:\\Program Files\\DroidExtend", the runtime directory is
    copied to a space-free folder and pythonnet is pointed at that copy.
    """
    folder = os.path.dirname(os.path.abspath(pythonnet_path))
    dll = os.path.join(folder, "runtime", "Python.Runtime.dll")
    if " " not in folder or not os.path.isfile(dll):
        return folder
    target = _no_space_dir()
    if not target:
        return folder
    try:
        dst = os.path.join(target, "runtime")
        if not os.path.isdir(dst):
            os.makedirs(dst)
        dst_dll = os.path.join(dst, "Python.Runtime.dll")
        if (not os.path.isfile(dst_dll)
                or os.path.getsize(dst_dll) != os.path.getsize(dll)):
            shutil.copy2(dll, dst_dll)
        _trace("clr copy: %s" % (dst_dll,))
        return target
    except Exception as exc:
        _trace("clr copy failed %r" % (exc,))
        return folder


def _fix_webview_dlls():
    """Point pywebview's native interop DLLs at a space-free copy of its lib folder.

    .NET refuses to load them from a path containing a space ("attempt to load an
    assembly from a network location"), and both the repository checkout and the
    installer's default folder have one.
    """
    try:
        from webview import util as _util
    except Exception:
        return
    lib = os.path.join(os.path.dirname(os.path.abspath(_util.__file__)), "lib")
    if " " not in lib or not os.path.isdir(lib):
        return
    target = _no_space_dir()
    if not target:
        return
    dst = os.path.join(target, "webview-lib")
    try:
        core = os.path.join(lib, "Microsoft.Web.WebView2.Core.dll")
        if not os.path.isfile(os.path.join(dst, "Microsoft.Web.WebView2.Core.dll")):
            if os.path.isdir(dst):
                shutil.rmtree(dst, ignore_errors=True)
            shutil.copytree(lib, dst)
        _trace("webview lib: %s" % (dst,))
    except Exception as exc:
        _trace("webview lib failed %r" % (exc,))
        return

    def _path(name):
        first = os.path.join(dst, name)
        if os.path.exists(first):
            return first
        second = os.path.join(dst, "runtimes", name, "native")
        if os.path.exists(second):
            return second
        return os.path.join(lib, name)

    _util.interop_dll_path = _path


_CLR_CONFIG = """<?xml version="1.0" encoding="utf-8"?>
<configuration>
  <startup useLegacyV2RuntimeActivationPolicy="true">
    <supportedRuntime version="v4.0" sku=".NETFramework,Version=v4.8" />
  </startup>
  <runtime>
    <loadFromRemoteSources enabled="true" />
  </runtime>
</configuration>
"""


def _clr_config(home):
    """AppDomain config that lets .NET load assemblies from paths it distrusts.

    pywebview's WebView2 interop DLLs live next to the executable, and when that
    folder contains a space .NET refuses them ("attempt to load an assembly from
    a network location").  loadFromRemoteSources is the documented switch.
    """
    path = os.path.join(home, "DroidExtend.exe.config")
    try:
        with open(path, "w", encoding="utf-8") as f:
            f.write(_CLR_CONFIG)
        if " " not in path:
            return path
    except Exception as exc:
        _trace("clr config failed %r" % (exc,))
    return None


def _load_clr():
    """Load pythonnet by hand, through a path .NET can actually open.

    pythonnet resolves Python.Runtime.dll from its own __file__; clr_loader then
    hands that path to .NET Framework, which fails on paths containing a space
    ("D:\\dsh projects\\...") with

        Failed to resolve Python.Runtime.Loader.Initialize

    and WebView2 cannot start until the CLR is up.  Pointing __file__ at the 8.3
    short form of the same folder fixes it, and the installer's default folder
    ("C:\\Program Files\\DroidExtend") needs it too.
    """
    try:
        import pythonnet
    except Exception:
        return
    try:
        home = _clr_assembly_dir(pythonnet.__file__)
        pythonnet.__file__ = os.path.join(home, "__init__.py")
        _trace("clr: %s" % (pythonnet.__file__,))
        config = _clr_config(home)
        if config:
            _trace("clr config: %s" % (config,))
            pythonnet.load("netfx", config_file=config)
        else:
            pythonnet.load()
        _trace("clr ok")
    except Exception as exc:
        _trace("clr fail %r" % (exc,))
        ctypes.windll.user32.MessageBoxW(
            None,
            "无法初始化 .NET 运行时，界面起不来。\n\n"
            "%r\n\n请把程序放到不含空格的目录，或安装 .NET Framework 4.8。"
            % (exc,),
            "DroidExtend", 0x10)
        raise SystemExit(1)


_load_clr()

try:
    import webview                                                         # noqa: E402
except Exception as exc:                                                   # pragma: no cover
    ctypes.windll.user32.MessageBoxW(
        None,
        "缺少 pywebview，界面起不来。请先装一次：\n\n"
        "    pip install pywebview\n\n(%s)" % exc,
        "DroidExtend", 0x10)
    raise SystemExit(1)

_trace("webview imported")
_fix_webview_dlls()
import core as core_mod                                                    # noqa: E402
from bridge import Bridge                                                  # noqa: E402
_trace("core imported")


# WebView2 is not part of Windows 10 by default -- Win11 and updated Win10 boxes
# have it, a fresh Win10 does not.  Without it pywebview cannot create the window
# at all, and a windowed build would just vanish, so ask before it gets that far.
WEBVIEW2_URL = "https://go.microsoft.com/fwlink/p/?LinkId=2124703"
_WEBV2_CLIENT = "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"


def _webview2_installed():
    """Look for the Evergreen runtime.  Unknown answers count as installed."""
    try:
        import winreg
    except Exception:
        return True
    sep = chr(92)
    roots = [
        (winreg.HKEY_LOCAL_MACHINE,
         "SOFTWARE" + sep + "WOW6432Node" + sep + "Microsoft" + sep
         + "EdgeUpdate" + sep + "Clients" + sep + _WEBV2_CLIENT),
        (winreg.HKEY_LOCAL_MACHINE,
         "SOFTWARE" + sep + "Microsoft" + sep + "EdgeUpdate" + sep
         + "Clients" + sep + _WEBV2_CLIENT),
        (winreg.HKEY_CURRENT_USER,
         "Software" + sep + "Microsoft" + sep + "EdgeUpdate" + sep
         + "Clients" + sep + _WEBV2_CLIENT),
    ]
    found = False
    for root, path in roots:
        try:
            with winreg.OpenKey(root, path) as k:
                pv, _ = winreg.QueryValueEx(k, "pv")
        except OSError:
            continue
        found = True
        if pv and pv != "0.0.0.0":
            return True
    # Entries exist but every version is 0.0.0.0 -> not really installed.
    return False if found else True


def _need_webview2():
    """Say what is missing, offer the download page, then stop."""
    msg = ("这台机器上没有 Microsoft Edge WebView2 运行时，界面起不来。\n\n"
           "Win11 一般自带；Win10 需要装一次（很小，一次就好）。\n\n"
           "点「确定」打开微软的下载页。")
    _trace("webview2 missing")
    try:
        if ctypes.windll.user32.MessageBoxW(None, msg, "DroidExtend", 0x01) == 1:
            os.startfile(WEBVIEW2_URL)
    except Exception:
        pass
    raise SystemExit(1)


def _web_dir():
    """index.html lives next to the sources, or inside the PyInstaller bundle."""
    here = [os.path.join(HERE, "web")]
    frozen = [os.path.join(getattr(sys, "_MEIPASS", ""), "web"),
              os.path.join(os.path.dirname(sys.executable), "web")]
    for cand in (frozen if getattr(sys, "frozen", False) else []) + here:
        if os.path.isfile(os.path.join(cand, "index.html")):
            return cand
    return here[0]


WEB = _web_dir()
TITLE = "DroidExtend"
DESIGN_W, DESIGN_H = 1000, 640
MIN_W, MIN_H = 880, 600

# What the autostart entry passes in (host/autostart.py writes the command).
MINIMIZED = "--minimized" in sys.argv     # keep the window out of the way
AUTOSTREAM = "--stream" in sys.argv       # start streaming by itself


def _no_windowed_game_opt():
    """Ask Windows 11 not to treat this window as a game.

    Settings > System > Display > Graphics > "Optimisations for windowed games"
    makes the compositor present a newly shown window differently, which shows
    up as a window that appears at one size and then snaps to another.  The
    switch is per executable and lives in the registry; set it once here so the
    behaviour does not depend on the user finding that page.  Only the packaged
    build does this -- during development the executable path changes anyway.
    """
    if not getattr(sys, "frozen", False):
        return
    try:
        import winreg
    except Exception:
        return
    key = r"Software\Microsoft\DirectX\UserGpuPreferences"
    try:
        k = winreg.CreateKeyEx(winreg.HKEY_CURRENT_USER, key, 0,
                               winreg.KEY_READ | winreg.KEY_WRITE)
    except OSError:
        return
    try:
        exe = os.path.abspath(sys.executable)
        try:
            have, _kind = winreg.QueryValueEx(k, exe)
        except OSError:
            have = ""
        have = str(have or "")
        if "SwapEffectUpgradeEnable=0" in have:
            return
        name = "SwapEffectUpgradeEnable="
        if name in have:
            i = have.index(name)
            j = have.find(";", i)
            if j < 0:
                j = len(have)
            new = have[:i] + "SwapEffectUpgradeEnable=0" + have[j:]
        else:
            tail = "" if not have or have.endswith(";") else ";"
            new = have + tail + (" " if have else "") + "SwapEffectUpgradeEnable=0;"
        winreg.SetValueEx(k, exe, 0, winreg.REG_SZ, new)
        _trace("windowed game optimisation disabled for %s" % exe)
    except OSError:
        pass
    finally:
        k.Close()


def _scale():
    """Real pixels per CSS pixel: 1.25 on a 125% desktop.

    set_dpi_aware() returns the mode it managed to get ("per-monitor-v2"), not
    a number, so the DPI has to be read back from the device context; the old
    float(...) of that name always raised and every window was built at 1.0.
    """
    try:
        import win_display as wd
        wd.set_dpi_aware()
    except Exception:
        pass
    try:
        hdc = ctypes.windll.user32.GetDC(0)
        dpi = ctypes.windll.gdi32.GetDeviceCaps(hdc, 88)      # LOGPIXELSX
        ctypes.windll.user32.ReleaseDC(0, hdc)
        if 72 <= dpi <= 480:
            return dpi / 96.0
    except Exception:
        pass
    return 1.0


def _geometry(settings, scale):
    """Where the window goes.

    The saved rectangle is a whole window frame in real pixels and is used as
    it is; the fallback is the design viewport, and the caller adds whatever
    border the OS draws around the page (see _frame_pad).
    """
    try:
        spec = str(settings.get("window") or "")
        if "x" in spec and "+" in spec:
            size, rest = spec.split("+", 1)
            _w, _h = size.split("x")
            _x, _y = rest.split("+")
            w, h = int(_w), int(_h)
            if 400 <= w <= 8000 and 300 <= h <= 6000:
                return (int(_x), int(_y), w, h, True)
    except Exception:
        pass
    return (None, None, int(DESIGN_W * scale), int(DESIGN_H * scale), False)


def _frame_pad(hwnd):
    """The border and caption the window manager draws around the page."""
    class RECT(ctypes.Structure):
        _fields_ = [("left", ctypes.c_long), ("top", ctypes.c_long),
                    ("right", ctypes.c_long), ("bottom", ctypes.c_long)]
    r, c = RECT(), RECT()
    user32 = ctypes.windll.user32
    user32.GetWindowRect(hwnd, ctypes.byref(r))
    user32.GetClientRect(hwnd, ctypes.byref(c))
    return ((r.right - r.left) - c.right, (r.bottom - r.top) - c.bottom)


def _logical(px_size, scale):
    """create_window() takes CSS pixels, Win32 takes real ones."""
    return max(1, int(round(px_size / (scale or 1.0))))


def _webview_storage_dir():
    """Where WebView2 keeps its user data, or None for pywebview's default.

    {app}\\_runtime\\webview2 keeps the profile inside the install folder as
    well (the uninstaller removes \\_runtime wholesale), instead of the
    %LOCALAPPDATA%\\pywebview default.  start() raises when the folder cannot
    be created or written, so an unwritable one falls back to the default.
    """
    folder = os.path.join(_program_dir(), "_runtime", "webview2")
    try:
        os.makedirs(folder, exist_ok=True)
        if os.access(folder, os.W_OK):
            return folder
        _trace("webview data dir not writable: %s" % (folder,))
    except (OSError, PermissionError) as exc:
        _trace("webview data dir failed %r" % (exc,))
    return None


def _push_maxed(window, maxed):
    """Tell the page whether the window is maximized, so the icon can follow."""
    try:
        window.evaluate_js("window.setMaxed && window.setMaxed(%s)"
                           % ("true" if maxed else "false"))
    except Exception:
        pass


def main():
    _no_windowed_game_opt()
    # Only one copy may run: a second one would build a second window, a second
    # tray icon and a second session, and fight the first over the virtual
    # screen.  Whoever comes second raises the window of the first and leaves.
    if not fx.single_instance():
        if not fx.activate_existing(TITLE):
            _trace("another copy is running, its window was not found")
        else:
            _trace("another copy is running, raised its window")
        return
    scale = _scale()
    if not _webview2_installed():
        _need_webview2()
    core = core_mod.Core()
    _trace("core ready")
    bridge = Bridge(core)
    x, y, w, h, saved_rect = _geometry(core.settings, scale)
    lw, lh = _logical(w, scale), _logical(h, scale)
    url = "file:///" + os.path.join(WEB, "index.html").replace("\\", "/")
    window = webview.create_window(
        TITLE, url=url,
        width=lw, height=lh,
        min_size=(MIN_W, MIN_H),
        frameless=True,
        easy_drag=False,
        background_color="#0E0F12",
        # Created invisible on purpose: pywebview picks its own size and place
        # for the frame it creates, and both are wrong (the page then gets a
        # 972x588 viewport instead of 1000x640).  after_start() fixes the
        # rectangle before the first ShowWindow, so the window never appears
        # at one size and then jumps to another.
        hidden=True,
        js_api=bridge,
    )

    def after_start(window):
        bridge._view = window
        time.sleep(1.2)
        # A frozen build loads the CLR and WebView2 before the form exists, so
        # one look is not enough.  Without a handle the rectangle below is
        # skipped and the window comes up at pywebview's own size -- that is
        # the window users see grow or shrink right after start-up.
        hwnd = 0
        for _ in range(50):
            hwnd = fx.find_hwnd(TITLE, os.getpid())
            if hwnd:
                break
            time.sleep(0.2)
        win = None
        if hwnd:
            win = fx.Win(hwnd, scale, on_state=lambda m: _push_maxed(window, m))
            bridge._win = win
            # Windows asks before it goes down, and that is the moment the
            # virtual screen has to be let go of (issue #6).
            win.on_shutdown = core.prepare_power_off
            dark = core.settings.get("theme", "dark") != "light"
            win.dark_frame(dark)
            # The page's title bar is only a caption once the WebView window
            # says so; that is what puts the shell's own drag loop in charge.
            win.hook_caption()
            # The band is cut out of the page, so the title bar is painted by
            # this process now; it needs the same words the page would show.
            win.set_caption(TITLE, "安卓拓展屏", "v" + (core.version or ""))
            win.set_caption_theme(dark)
            threading.Timer(1.5, win.hook_caption).start()
            win.frame_colors(fx.FRAME_BG_DARK if dark else fx.FRAME_BG_LIGHT,
                             fx.FRAME_LINE_DARK if dark else fx.FRAME_LINE_LIGHT)
            # Always size it: a saved frame wins, otherwise the design viewport
            # plus the border Windows adds around it.  Doing this while the
            # window is still hidden is what keeps the start-up jump away.
            fw, fh = w, h
            if not saved_rect:
                pad_w, pad_h = _frame_pad(hwnd)
                fw, fh = fw + pad_w, fh + pad_h
            nx, ny = x, y
            if nx is None or ny is None:
                wa = fx.work_area(0, 0)          # first start: middle of the screen
                nx = wa[0] + (wa[2] - wa[0] - fw) // 2
                ny = wa[1] + (wa[3] - wa[1] - fh) // 2
            win.set_rect(nx, ny, fw, fh)
            _push_maxed(window, win.is_zoomed())
        if not MINIMIZED:
            # Not window.show(): pywebview puts its own rectangle back when it
            # is asked to show the form (measured: 1232x753 instead of the
            # 1268x818 set above, visible for about a second before the next
            # call corrected it -- that is the jump users report).  ShowWindow
            # through our own wrapper keeps what is already set.
            shown = False
            if win is not None:
                try:
                    win.show()
                    shown = True
                except Exception:
                    shown = False
            if not shown:
                try:
                    window.show()
                except Exception:
                    pass
        try:
            window.events.closing += bridge.on_closing
        except Exception:
            pass
        core.on_quit = bridge.quit_app
        if bridge.start_tray():
            core.log("托盘图标已就绪，关掉窗口会收进那里。")
        else:
            core.log("托盘图标没能显示，关闭窗口时只会最小化到任务栏。")
        core.log("界面已就绪")
        if MINIMIZED:
            # Long enough for the page to paint once, so the tray icon has a
            # window to hide; the stream keeps running either way.
            threading.Timer(2.0, bridge.hide_to_tray).start()
        if AUTOSTREAM:
            core.auto_stream()

    _trace("window created, starting event loop")
    try:
        # storage_path keeps the WebView2 profile in {app}\_runtime\webview2;
        # this pywebview has it (webview.start(..., storage_path=None)), and it
        # raises when the folder is unusable, hence the None fallback above.
        webview.start(after_start, window, gui="edgechromium",
                      storage_path=_webview_storage_dir())
        # Whatever the quit path started has to finish before the process goes
        # away: the virtual screen has to come off the desktop and the driver
        # has to be disabled, or the next start (and the next boot) inherits a
        # mess.  The thread destroys the window last, so this returns at once.
        try:
            worker = getattr(bridge, "_quit_worker", None)
            if worker is not None:
                worker.join(30)
        except Exception:
            pass
    except Exception as exc:                                               # pragma: no cover
        _trace("start failed %r" % (exc,))
        ctypes.windll.user32.MessageBoxW(
            None,
            "界面没能启动：\n\n%r\n\n"
            "如果反复出现，装一次 Microsoft Edge WebView2 运行时再试：\n%s"
            % (exc, WEBVIEW2_URL),
            "DroidExtend", 0x10)
        raise SystemExit(1)


if __name__ == "__main__":
    main()