"""Letting go of the virtual screen: on shutdown, on start-up, and on demand.

The one state this program can leave behind is the one issue #6 describes.  The
machine was switched off without quitting first, so the virtual screen stayed
attached to the desktop and the driver stayed enabled.  Windows remembers that
topology, puts the screen back at the same place the next time the driver
starts, and the computer comes up in "extend" mode onto a screen nothing is
streaming to.

Getting out of it is the same two steps wherever it happens -- disconnect the
screen from the desktop, then disable the device node so it is not started at
the next boot -- so they live here once:

* release_display()  the steps themselves: used by the shutdown hook, by the
                     start-up clean-up, and by the repair shortcut;
* fix_display()      the repair shortcut: the same, reported in a message box.
"""
import ctypes
import ctypes.wintypes as wt
import os

import i18n
import vdd as vd
import win_display as wd

# A root-enumerated device's instance id is fixed by the driver INF.  Passing it
# saves the PnP enumeration set_enabled_fast() would otherwise run: on the
# shutdown path there are about two seconds to spend in total, and a single
# Get-PnpDevice can take more than one of them.  A wrong id costs one failed
# pnputil call, which falls back to the slow but certain lookup.
NODE_ID = "ROOT\\DISPLAY\\0001"

TITLE = "DroidExtend"


def release_display(disable_node=True, fast=False, log=None):
    """Disconnect our virtual screens, then optionally disable the device node.

    The fast flag is for the shutdown path: it skips the lookup and every check
    that is not worth the seconds when the machine is about to stop.  Nothing in
    here raises -- the caller is a window procedure, or a clean-up that has to
    keep going whatever happens.

    Returns (ok, notes); notes is the same text the log got, for the message box.
    """
    notes = []

    def say(msg):
        notes.append(msg)
        if log:
            try:
                log(msg)
            except Exception:
                pass

    ok = True
    try:
        wd.set_dpi_aware()
    except Exception:
        pass
    try:
        left = [m.get("name") for m in wd.active_virtual_displays()]
    except Exception:
        left = []
    left = [n for n in left if n]
    if left:
        say(i18n.t("桌面上挂着 %d 块虚拟屏：%s",
                   "%d virtual screen(s) are on the desktop: %s")
            % (len(left), i18n.t("、", ", ").join(left)))
    try:
        gone = wd.cleanup_orphans(log=say) or []
    except Exception as e:
        gone = []
        ok = False
        say(i18n.t("把虚拟屏从桌面上摘下来失败：%s",
                   "could not disconnect the virtual screen: %s") % e)
    if left and not gone:
        # cleanup_orphans never takes away the last screen: a desktop with no
        # display at all is worse than one nobody is streaming to.
        say(i18n.t("桌面上只剩虚拟屏，没有动它（摘掉就没有显示器了）。",
                   "the virtual screen is the only display left, so it was kept."))
    if disable_node:
        done = True
        text = ""
        try:
            # The fixed instance id is tried first even off the shutdown path:
            # pnputil answers in about 0.1 s, while asking Windows for the
            # node's state (Get-PnpDevice) can take ten times that, and the
            # start-up clean-up happens before the window exists.  The adapter
            # enumeration is ctypes only, so asking it first is cheap, and it
            # skips the step entirely on a machine without the driver.
            if fast or any(wd.is_our_display(a) for a in wd.enum_adapters()):
                done, text = vd.set_enabled_fast(False, ids=(NODE_ID,))
            else:
                done = None            # nothing to disable: no driver at all
        except Exception as e:
            done, text = False, "%s" % e
        if done is None:
            pass
        elif done:
            say(i18n.t("虚拟显示器的设备节点已禁用，下次开机不会被启动。",
                       "the virtual display's device node is disabled, so it is "
                       "not started at the next boot."))
        else:
            ok = False
            say(i18n.t("禁用虚拟显示器的设备节点失败：%s",
                       "could not disable the virtual display's device node: %s")
                % (text or "?"))
    return ok, notes


def _box(title, body, warn=False):
    if os.environ.get("DX_NO_BOX"):
        # Only for the tests: a message box waits for a click, and there is
        # nobody to click it in a script.
        return
    try:
        u32 = ctypes.WinDLL("user32", use_last_error=True)
        u32.MessageBoxW.argtypes = [wt.HWND, wt.LPCWSTR, wt.LPCWSTR, wt.UINT]
        u32.MessageBoxW.restype = ctypes.c_int
        MB_ICONINFORMATION = 0x00000040
        MB_ICONWARNING = 0x00000030
        MB_SETFOREGROUND = 0x00010000
        MB_TOPMOST = 0x00040000
        u32.MessageBoxW(None, body, title,
                        (MB_ICONWARNING if warn else MB_ICONINFORMATION)
                        | MB_SETFOREGROUND | MB_TOPMOST)
    except Exception:
        pass


def running_window():
    """The hwnd of a copy that is already running, or 0."""
    try:
        u32 = ctypes.WinDLL("user32", use_last_error=True)
        u32.FindWindowW.argtypes = [wt.LPCWSTR, wt.LPCWSTR]
        u32.FindWindowW.restype = wt.HWND
        return int(u32.FindWindowW(None, TITLE) or 0)
    except Exception:
        return 0


def fix_display():
    """Repair shortcut: put the desktop back to one screen and say what happened.

    This is what the installer's shortcut runs, and what a stuck user can start
    from the Start menu.  It takes no window, no WebView and no session: the
    whole point is that it also runs on a machine where the program cannot
    start.
    """
    hwnd = running_window()
    if hwnd:
        # The running copy owns the screen: taking it away underneath it would
        # leave that copy streaming to nothing and confuse the next start.
        try:
            u32 = ctypes.WinDLL("user32", use_last_error=True)
            u32.ShowWindow(hwnd, 9)
            u32.SetForegroundWindow(hwnd)
        except Exception:
            pass
        _box(i18n.t("DroidExtend —— 屏幕修复", "DroidExtend -- screen repair"),
             i18n.t("DroidExtend 正在运行，先把它完全退出（托盘图标右键 → 完全退出），"
                    "再运行一次这个修复。",
                    "DroidExtend is running.  Quit it completely first (right-click "
                    "the tray icon -> Quit), then run this repair again."),
             warn=True)
        return 1
    ok, notes = release_display(disable_node=True)
    body = [n for n in notes if n]
    if body:
        body.append("")
    if ok:
        body.append(i18n.t(
            "现在桌面应该已经回到一块屏。如果画面还停在「扩展」模式，"
            "按 Win+P，选「仅电脑屏幕」。\n"
            "下次点「开始投屏」会自动重新启用虚拟显示器。",
            "The desktop should be back to a single screen.  If it still says "
            "Extend, press Win+P and choose PC screen only.\n"
            "Streaming again will switch the virtual display back on by itself."))
    else:
        body.append(i18n.t(
            "没能全部做完（见上面几行）。也可以直接去设备管理器，把「显示适配器」里的 "
            "Virtual Display Driver 右键禁用；那等于同样的事。",
            "Not everything could be done (see above).  Disabling Virtual Display "
            "Driver under Display adapters in Device Manager has the same effect."))
    _box(i18n.t("DroidExtend —— 屏幕修复", "DroidExtend -- screen repair"),
         "\n".join(body), warn=not ok)
    return 0 if ok else 1
