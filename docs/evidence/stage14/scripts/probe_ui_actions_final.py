import os, sys, time, json, re, glob, zipfile, subprocess, ctypes, ctypes.wintypes
sys.path.insert(0, r'D:\probe_test\stage11-e2e')
import common11 as c, harness11 as h
OUT = r'D:\probe_test\stage14\ui-actions-final'
os.makedirs(OUT, exist_ok=True)
DATA = r'D:\probe_test\stage14\data-ui-actions-final'
CHECKS = {}
def check(name, ok, detail=None):
    CHECKS[name] = bool(ok)
    print(('PASS ' if ok else 'FAIL ') + name + ((' | ' + str(detail)) if detail is not None else ''), flush=True)
def snap(hwnd, name):
    h.snap(hwnd, OUT, name + '.png')
def relclick(hwnd, x, y, wait=1.0):
    h.clk(hwnd, x, y, wait)
def list_visible_windows():
    res = {}
    def cb(h, lparam):
        try:
            if c.user32.IsWindowVisible(h):
                n = c.user32.GetWindowTextLengthW(h)
                if n > 0:
                    buf = ctypes.create_unicode_buffer(n + 1)
                    c.user32.GetWindowTextW(h, buf, n + 1)
                    pid = ctypes.wintypes.DWORD(0)
                    c.user32.GetWindowThreadProcessId(h, ctypes.byref(pid))
                    res[int(h)] = (buf.value, int(pid.value))
        except Exception:
            pass
        return True
    try:
        c.user32.EnumWindows(c.WNDENUMPROC(cb), 0)
    except Exception:
        pass
    return res

def wait_and_close_new_browser_window(before, timeout=14):
    t0 = time.time(); found = None
    while time.time() - t0 < timeout:
        after = list_visible_windows()
        for hh, (title, pid) in after.items():
            if hh in before:
                continue
            low = title.lower()
            if any(k in low for k in ('android', 'usb', 'developer', 'edge')):
                found = (hh, title, pid)
                break
        if found:
            break
        time.sleep(0.4)
    if not found:
        return None
    hh, title, pid = found
    c.user32.PostMessageW(hh, 0x0010, 0, 0)
    time.sleep(1.0)
    for _ in range(6):
        if not c.user32.IsWindow(hh):
            break
        c.user32.PostMessageW(hh, 0x0010, 0, 0)
        time.sleep(0.5)
    return {'hwnd': hh, 'title': title, 'pid': pid, 'closed': not bool(c.user32.IsWindow(hh))}
def main():
    adb_ok = h.ensure_adb()
    check('adb_up', adb_ok)
    if adb_ok: h.ensure_unlocked()
    c.ensure_stage(r'D:\dsh projects\droid-extend\dist\dx-app-3.2.0.exe')
    exe_sha = c.sha256_file(os.path.join(c.STAGE_DIR, 'DroidExtend.exe'))
    print('stage exe sha', exe_sha, flush=True)
    c.prepare_data_dir(DATA, {'mode':'mirror','fps':60,'touch':False,'close_action':'quit','log_verbose':False,'notify':False,'check_updates':True,'check_prerelease':False,'bitrate_mbps':40,'language':'zh'})
    proc = c.launch_gui(DATA)
    hwnd = h.find_pid_window(proc.pid, timeout=25)
    check('window_appeared', bool(hwnd), hwnd)
    if not hwnd: proc.kill(); return
    time.sleep(1.5)
    h.activate(hwnd)
    snap(hwnd, '01_main')
    # --- auto check (check_updates=true) ---
    pat, txt = c.wait_log(DATA, [r'已是最新版本 v3\.2\.0。'], timeout=25)
    log1 = c.readlog(DATA)
    check('auto_check_logged', pat is not None, [l for l in log1.splitlines() if '查询最新版本' in l or '最新版本' in l])
    check('auto_check_queried_github', '正在向 GitHub 查询最新版本' in log1)
    snap(hwnd, '02_auto_checked')
    # --- open About, manual check ---
    relclick(hwnd, 1288, 66, 1.3)
    relclick(hwnd, 85, 466, 1.3)
    snap(hwnd, '03_about')
    before = len(c.readlog(DATA))
    relclick(hwnd, 436, 278, 0.6)
    pat, txt = c.wait_log(DATA, [r'已是最新版本 v3\.2\.0。'], timeout=25, since=before)
    check('manual_check_logged', pat is not None, [l for l in c.readlog(DATA)[before:].splitlines()])
    time.sleep(0.7)
    snap(hwnd, '04_manual_toast')
    log_after = c.readlog(DATA)
    check('manual_check_query_line', log_after[before:].count('正在向 GitHub 查询最新版本') >= 1)
    # --- cursor check ---
    relclick(hwnd, 85, 256, 1.3)
    snap(hwnd, '05_device')
    before_c = len(c.readlog(DATA))
    relclick(hwnd, 555, 589, 0.5)
    pat, txt = c.wait_log(DATA, [r'光标绘制报告已生成', r'检测结束'], timeout=25, since=before_c)
    log_c = c.readlog(DATA)[before_c:]
    check('cursor_log_start', '光标绘制检测' in log_c and '正在读取这台机器上的系统光标' in log_c, [l for l in log_c.splitlines()][:8])
    check('cursor_log_done', ('光标绘制报告已生成' in log_c and '检测结束' in log_c), [l for l in log_c.splitlines()])
    m = re.search(r'光标绘制报告已生成：(.+?\.zip)', log_c)
    zpath = m.group(1).strip() if m else ''
    check('cursor_zip_exists', bool(zpath) and os.path.isfile(zpath), zpath)
    zinfo = {}
    if zpath and os.path.isfile(zpath):
        with zipfile.ZipFile(zpath) as z:
            names = z.namelist()
            bad = z.testzip()
            rep = z.read('report.txt').decode('utf-8', errors='replace')
            zinfo = {'entries': len(names), 'bad': bad, 'shapes': len([n for n in names if n.startswith('shapes/')]), 'has_log': 'log.txt' in names, 'report_len': len(rep), 'cursors': len(re.findall(r'判定=', rep))}
        check('cursor_zip_valid', zinfo['bad'] is None and zinfo['entries'] >= 45 and zinfo['shapes'] >= 30 and zinfo['report_len'] > 500, zinfo)
        import shutil; shutil.copy2(zpath, os.path.join(OUT, 'cursor-report.zip'))
    time.sleep(0.8)
    snap(hwnd, '06_cursor_done')
    # --- install USB driver (no bundled driver -> message + open URL) ---
    wins_before = list_visible_windows()
    before_u = len(c.readlog(DATA))
    relclick(hwnd, 914, 641, 0.5)
    pat, txt = c.wait_log(DATA, [r'本程序没有随包提供 USB 驱动'], timeout=20, since=before_u)
    time.sleep(1.0)
    log_u = c.readlog(DATA)[before_u:]
    check('usb_driver_missing_log', '本程序没有随包提供 USB 驱动' in log_u, [l for l in log_u.splitlines()][:6])
    check('usb_driver_advice', '先试试这个' in log_u and 'MTP' in log_u, [l for l in log_u.splitlines()][:8])
    check('usb_driver_url_in_log', 'developer.android.com' in log_u, None)
    win = wait_and_close_new_browser_window(wins_before)
    check('usb_driver_window_opened', bool(win), win)
    check('usb_driver_window_closed', bool(win and win.get('closed')), win)
    snap(hwnd, '07_usb_driver')
    time.sleep(1.5)
    # --- linkspeed ---
    before_l = len(c.readlog(DATA))
    relclick(hwnd, 555, 538, 0.5)
    pat, txt = c.wait_log(DATA, [r'链路实测:|链路测速失败|没有可用的安卓设备|手机没有回报|手机没有回连|手机上没有 toybox'], timeout=60, since=before_l)
    time.sleep(0.8)
    log_l = c.readlog(DATA)[before_l:]
    lines_l = [l for l in log_l.splitlines() if any(k in l for k in ['测速','链路','测量','USB','Mbps','码率'])]
    check('linkspeed_started', '正在测量' in log_l or '链路测速失败' in log_l or '没有可用的安卓设备' in log_l, lines_l[:6])
    check('linkspeed_finished', bool(re.search(r'链路 .*Mbps|链路测速失败|没有可用的安卓设备', log_l)), lines_l[-6:])
    snap(hwnd, '08_linkspeed')
    # reverse cleaned?
    rc, out = h.adb('reverse', '--list')
    rev = out.strip()
    time.sleep(1.5)
    # --- quit ---
    gq = c.graceful_quit(proc, hwnd, DATA)
    check('graceful_quit', gq.get('exit_code') == 0, gq)
    final_log = c.readlog(DATA)
    check('clean_shutdown_log', '收尾完成，退出。' in final_log)
    res = {'exe_sha256': exe_sha, 'checks': CHECKS, 'cursor_zip': zinfo, 'adb_reverse_left': rev, 'graceful_quit': gq, 'usb_driver_window': win}
    res['pass'] = sum(1 for v in CHECKS.values() if v); res['total'] = len(CHECKS)
    with open(os.path.join(OUT, 'result.json'), 'w', encoding='utf-8') as f: json.dump(res, f, ensure_ascii=False, indent=2)
    import shutil; shutil.copy2(os.path.join(DATA, 'DroidExtend.log'), os.path.join(OUT, 'DroidExtend.log'))
    print('SUMMARY %d/%d' % (res['pass'], res['total']), flush=True)
if __name__ == '__main__': main()