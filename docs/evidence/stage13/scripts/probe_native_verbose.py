# -*- coding: utf-8 -*-
import os, sys, json, time, re, shutil, subprocess, threading, ctypes
import ctypes.wintypes as wt
sys.path.insert(0, r'D:\probe_test\stage11-e2e')
import common11 as c, harness11 as h

OUT = r'D:\probe_test\stage13\native-verbose'
os.makedirs(OUT, exist_ok=True)
DATA = r'D:\probe_test\stage13\data-native-simple'
DATA2 = r'D:\probe_test\stage13\data-native-verbose'
CHECKS = {}

def check(name, ok, detail=None):
    CHECKS[name] = bool(ok)
    print(('PASS ' if ok else 'FAIL ') + name + ((' | ' + str(detail)) if detail is not None else ''), flush=True)

def snap(hwnd, name):
    h.snap(hwnd, OUT, name + '.png')

# ---- no-console-window / no-console-child audit ----
u = ctypes.windll.user32; k = ctypes.windll.kernel32
OFFENDING_EXES = {'powershell.exe', 'pwsh.exe', 'cmd.exe', 'conhost.exe', 'ffmpeg.exe', 'droidcapture.exe', 'windowsterminal.exe', 'wt.exe'}
SHELL_EXES = {'powershell.exe', 'pwsh.exe', 'cmd.exe', 'windowsterminal.exe', 'wt.exe'}
CONSOLE_CLASSES = {'ConsoleWindowClass', 'CASCADIA_HOSTING_WINDOW_CLASS', 'PseudoConsoleWindow'}
EnumProc = ctypes.WINFUNCTYPE(ctypes.c_bool, wt.HWND, wt.LPARAM)
TH32CS_SNAPPROCESS = 0x2
class PROCESSENTRY32W(ctypes.Structure):
    _fields_ = [('dwSize', wt.DWORD), ('cntUsage', wt.DWORD), ('th32ProcessID', wt.DWORD),
                ('th32DefaultHeapID', ctypes.c_void_p), ('th32ModuleID', wt.DWORD), ('cntThreads', wt.DWORD),
                ('th32ParentProcessID', wt.DWORD), ('pcPriClassBase', ctypes.c_long), ('dwFlags', wt.DWORD),
                ('szExeFile', wt.WCHAR * 260)]
def proc_name(pid):
    hnd = k.OpenProcess(0x1000, False, int(pid))
    if not hnd: return ''
    buf = ctypes.create_unicode_buffer(1024); n = wt.DWORD(1024)
    ok = k.QueryFullProcessImageNameW(hnd, 0, buf, ctypes.byref(n)); k.CloseHandle(hnd)
    return buf.value.split('\\')[-1].lower() if ok else ''
def proc_table():
    snap = k.CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
    if snap in (0, -1, ctypes.c_void_p(-1).value): return []
    pe = PROCESSENTRY32W(); pe.dwSize = ctypes.sizeof(PROCESSENTRY32W)
    rows = []
    if k.Process32FirstW(snap, ctypes.byref(pe)):
        while True:
            rows.append((pe.th32ProcessID, pe.th32ParentProcessID, pe.szExeFile.lower()))
            if not k.Process32NextW(snap, ctypes.byref(pe)): break
    k.CloseHandle(snap)
    return rows
def descendants(root_pid):
    rows = proc_table(); by_parent = {}
    for pid, ppid, name in rows: by_parent.setdefault(ppid, []).append((pid, name))
    out = []; stack = [int(root_pid)]; seen = set()
    while stack:
        p = stack.pop()
        for pid, name in by_parent.get(p, []):
            if pid in seen: continue
            seen.add(pid); out.append((pid, name)); stack.append(pid)
    return out
def visible_windows():
    rows = []
    def cb(hwnd, lp):
        if not u.IsWindowVisible(hwnd): return True
        cls = ctypes.create_unicode_buffer(256); u.GetClassNameW(hwnd, cls, 256)
        ttl = ctypes.create_unicode_buffer(256); u.GetWindowTextW(hwnd, ttl, 256)
        pid = wt.DWORD(); u.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
        rows.append((cls.value, ttl.value[:60], pid.value, proc_name(pid.value)))
        return True
    u.EnumWindows(EnumProc(cb), 0)
    return rows
class Audit:
    def __init__(self):
        self.stop = threading.Event(); self.root_pids = set(); self.bad_windows = {}; self.bad_procs = {}
        self.descendants_seen = set(); self.visible_app = {}; self.samples = 0
    def add_root(self, pid): self.root_pids.add(int(pid))
    def run(self):
        while not self.stop.is_set():
            self.samples += 1
            for cls, ttl, pid, exe in visible_windows():
                if cls in CONSOLE_CLASSES or exe in OFFENDING_EXES:
                    self.bad_windows[(cls, exe, ttl)] = self.bad_windows.get((cls, exe, ttl), 0) + 1
                if exe == 'droidextend.exe': self.visible_app[(cls, ttl)] = self.visible_app.get((cls, ttl), 0) + 1
            for root in list(self.root_pids):
                for pid, name in descendants(root):
                    self.descendants_seen.add(name)
                    if name in SHELL_EXES:
                        self.bad_procs[name] = self.bad_procs.get(name, 0) + 1
            time.sleep(0.05)
    def start(self): threading.Thread(target=self.run, daemon=True).start()
    def finish(self): self.stop.set(); time.sleep(0.15)

def main():
    h.ensure_adb()
    c.ensure_stage(r'D:\dsh projects\droid-extend\dist\dx-app-3.1.0.exe')
    audit = Audit(); audit.start()
    base = {'mode':'mirror','fps':60,'touch':False,'close_action':'quit','notify':False,'encoder':'h264_nvenc','backend':'auto','draw_mouse':True,'log_verbose':False}
    res = {'exe_sha256': c.sha256_file(os.path.join(c.STAGE_DIR, 'DroidExtend.exe')), 'checks': CHECKS}
    # ---- run 1: simple log with native backend ----
    c.prepare_data_dir(DATA, base)
    proc = c.launch_gui(DATA); audit.add_root(proc.pid)
    hwnd = h.find_pid_window(proc.pid, timeout=25)
    check('r1_window_appeared', bool(hwnd))
    if not hwnd: proc.kill(); return
    c.wait_log(DATA, [r'DroidExtend v3\.1\.0 启动'], timeout=20); time.sleep(0.6)
    snap(hwnd, 'r1_01_main_simple')
    h.activate(hwnd); h.clk(hwnd, 1089, 281, 0.8)
    pat, _ = c.wait_log(DATA, [r'first frame rendered', r'投屏失败', r'开始失败', r'启动失败', r'连接失败', r'启动超时'], timeout=60)
    check('r1_started', pat == r'first frame rendered', pat)
    t0 = time.time(); stats = []
    while time.time() - t0 < 22:
        log_s = c.readlog(DATA); stats = c.parse_host_stats(log_s)
        if stats and '  [native]' not in log_s: break
        time.sleep(0.6)
    log_s = c.readlog(DATA)
    check('r1_simple_has_native_output', '原生采集输出:' in log_s, [l for l in log_s.splitlines() if '原生采集' in l][:2])
    check('r1_simple_backend_native', ('编码器 h264_nvenc / 采集 native' in log_s), [l for l in log_s.splitlines() if '编码器' in l][:2])
    check('r1_simple_no_native_diag', ('  [native]' not in log_s), [l for l in log_s.splitlines() if '  [native]' in l][:2])
    check('r1_simple_no_pointer_shape', ('pointer shape:' not in log_s), None)
    check('r1_simple_no_level_tags', ('[INFO]' not in log_s and '[DEBUG]' not in log_s and '[WARN]' not in log_s), [l for l in log_s.splitlines() if '[INFO]' in l or '[DEBUG]' in l][:2])
    check('r1_simple_no_shell_debug', ('dx-shell stage' not in log_s and 'webview built' not in log_s and 'tray icon ready' not in log_s), None)
    check('r1_has_stats', bool(stats), stats[-1] if stats else None)
    d1 = {n for _, n in descendants(proc.pid)}
    check('r1_native_child_running', 'droidcapture.exe' in d1, sorted(d1))
    check('r1_native_no_shell_or_ffmpeg_child', not (d1 & SHELL_EXES) and 'ffmpeg.exe' not in d1, sorted(d1))
    snap(hwnd, 'r1_02_streaming_simple')
    ok_stop, _ = c.stop_stream_click(hwnd, DATA)
    check('r1_stop_ok', ok_stop)
    gq = c.graceful_quit(proc, hwnd, DATA)
    check('r1_exit_0', gq.get('exit_code') == 0, gq)
    shutil.copy2(os.path.join(DATA, 'DroidExtend.log'), os.path.join(OUT, 'r1_simple.log'))
    # ---- run 2: verbose log with native backend ----
    base2 = dict(base); base2['log_verbose'] = True
    c.prepare_data_dir(DATA2, base2)
    proc2 = c.launch_gui(DATA2); audit.add_root(proc2.pid)
    hwnd2 = h.find_pid_window(proc2.pid, timeout=25)
    check('r2_window_appeared', bool(hwnd2))
    if not hwnd2: proc2.kill(); return
    c.wait_log(DATA2, [r'DroidExtend v3\.1\.0 启动'], timeout=20); time.sleep(0.6)
    h.activate(hwnd2); h.clk(hwnd2, 1089, 281, 0.8)
    pat2, _ = c.wait_log(DATA2, [r'first frame rendered', r'投屏失败', r'开始失败', r'启动失败', r'连接失败', r'启动超时'], timeout=60)
    check('r2_started', pat2 == r'first frame rendered', pat2)
    t0 = time.time(); log_v = ''
    while time.time() - t0 < 28:
        log_v = c.readlog(DATA2)
        if '  [native]' in log_v and 'pointer shape:' in log_v and c.parse_host_stats(log_v): break
        time.sleep(0.7)
    log_v = c.readlog(DATA2)
    check('r2_verbose_has_info', '[INFO]' in log_v, None)
    check('r2_verbose_has_native_diag', ('  [native]' in log_v), [l for l in log_v.splitlines() if '  [native]' in l][:3])
    check('r2_verbose_has_pointer_shape', ('pointer shape:' in log_v), [l for l in log_v.splitlines() if 'pointer shape:' in l][:2])
    check('r2_verbose_has_native_output', '原生采集输出:' in log_v, None)
    check('r2_has_stats', bool(c.parse_host_stats(log_v)), c.parse_host_stats(log_v)[-1] if c.parse_host_stats(log_v) else None)
    snap(hwnd2, 'r2_01_streaming_verbose')
    ok_stop2, _ = c.stop_stream_click(hwnd2, DATA2)
    check('r2_stop_ok', ok_stop2)
    gq2 = c.graceful_quit(proc2, hwnd2, DATA2)
    check('r2_exit_0', gq2.get('exit_code') == 0, gq2)
    shutil.copy2(os.path.join(DATA2, 'DroidExtend.log'), os.path.join(OUT, 'r2_verbose.log'))
    # ---- run 3: gdigrab + libx264 (software path) with the same audit ----
    DATA3 = r'D:\probe_test\stage13\data-gdigrab-simple'
    base3 = dict(base); base3['encoder'] = 'libx264'; base3['backend'] = 'gdigrab'; base3['log_verbose'] = False
    c.prepare_data_dir(DATA3, base3)
    proc3 = c.launch_gui(DATA3); audit.add_root(proc3.pid)
    hwnd3 = h.find_pid_window(proc3.pid, timeout=25)
    check('r3_window_appeared', bool(hwnd3))
    if hwnd3:
        c.wait_log(DATA3, [r'DroidExtend v3\.1\.0 启动'], timeout=20); time.sleep(0.6)
        h.activate(hwnd3); h.clk(hwnd3, 1089, 281, 0.8)
        pat3, _ = c.wait_log(DATA3, [r'first frame rendered', r'投屏失败', r'开始失败', r'启动失败', r'连接失败', r'启动超时'], timeout=60)
        check('r3_started', pat3 == r'first frame rendered', pat3)
        t0 = time.time(); stats3 = []
        while time.time() - t0 < 18:
            log3 = c.readlog(DATA3); stats3 = c.parse_host_stats(log3)
            if stats3: break
            time.sleep(0.6)
        log3 = c.readlog(DATA3)
        check('r3_gdigrab_backend', '编码器 libx264 / 采集 gdigrab' in log3, [l for l in log3.splitlines() if '编码器' in l][:2])
        check('r3_simple_no_level_tags', ('[INFO]' not in log3 and '[DEBUG]' not in log3), None)
        d3 = {n for _, n in descendants(proc3.pid)}
        check('r3_ffmpeg_child_hidden', 'ffmpeg.exe' in d3, sorted(d3))
        check('r3_no_shell_child', not (d3 & SHELL_EXES), sorted(d3))
        snap(hwnd3, 'r3_01_streaming_gdigrab')
        ok_stop3, _ = c.stop_stream_click(hwnd3, DATA3)
        check('r3_stop_ok', ok_stop3)
        gq3 = c.graceful_quit(proc3, hwnd3, DATA3)
        check('r3_exit_0', gq3.get('exit_code') == 0, gq3)
        shutil.copy2(os.path.join(DATA3, 'DroidExtend.log'), os.path.join(OUT, 'r3_gdigrab.log'))
    audit.finish()
    check('nowindow_samples', audit.samples >= 20, audit.samples)
    check('nowindow_no_visible_console', not audit.bad_windows, dict(list(audit.bad_windows.items())[:5]))
    check('nowindow_no_shell_children', not audit.bad_procs, dict(list(audit.bad_procs.items())[:5]))
    check('nowindow_app_window_seen', any(x[0] == 'Tao Thread Event Target' for x in audit.visible_app), list(audit.visible_app.items())[:3])
    res['audit'] = {'samples': audit.samples, 'bad_windows': list(audit.bad_windows), 'bad_procs': dict(audit.bad_procs), 'descendants': sorted(audit.descendants_seen), 'visible_app': list(audit.visible_app)}
    res['checks'] = CHECKS; res['pass'] = sum(1 for v in CHECKS.values() if v); res['total'] = len(CHECKS)
    with open(os.path.join(OUT, 'native_verbose.json'), 'w', encoding='utf-8') as f: json.dump(res, f, ensure_ascii=False, indent=2)
    print('SUMMARY %d/%d' % (res['pass'], res['total']))
if __name__ == '__main__': main()