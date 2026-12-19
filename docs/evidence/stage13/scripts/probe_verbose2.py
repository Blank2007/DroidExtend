import os, sys, json, time, re, datetime, shutil
sys.path.insert(0, r'D:\probe_test\stage11-e2e')
import common11 as c, harness11 as h
OUT = r'D:\probe_test\stage13\verbose-probe3'
os.makedirs(OUT, exist_ok=True)
DATA = r'D:\probe_test\stage13\data-probe-verbose3-r1'
DATA2 = r'D:\probe_test\stage13\data-probe-verbose3-r2'
CHECKS = {}
def check(name, ok, detail=None):
    CHECKS[name] = bool(ok)
    print(('PASS ' if ok else 'FAIL ') + name + ((' | ' + str(detail)) if detail is not None else ''))
def snap(hwnd, name):
    h.snap(hwnd, OUT, name + '.png')
def click_gear(hwnd): h.clk(hwnd, 1288, 66, 1.2)
def click_boot_nav(hwnd): h.clk(hwnd, 75, 300, 1.2)
def click_done(hwnd): h.clk(hwnd, 1249, 121, 1.2)
def click_log_toggle(hwnd): h.clk(hwnd, 391, 554, 1.5)
def main():
    h.ensure_adb()
    c.ensure_stage(r'D:\dsh projects\droid-extend\dist\dx-app-3.1.0.exe')
    res = {'exe_sha256': c.sha256_file(os.path.join(c.STAGE_DIR, 'DroidExtend.exe')), 'checks': CHECKS}
    # ---- run 1: simple -> toggle verbose while streaming -> toggle off ----
    c.prepare_data_dir(DATA, {'mode':'mirror','fps':60,'touch':False,'close_action':'quit','log_verbose':False,'notify':False})
    proc = c.launch_gui(DATA)
    hwnd = h.find_pid_window(proc.pid, timeout=25)
    check('r1_window_appeared', bool(hwnd))
    if not hwnd: proc.kill(); return
    c.wait_log(DATA, [r'DroidExtend v3\.1\.0 启动'], timeout=20)
    time.sleep(1.0)
    log1 = c.readlog(DATA)
    now_local = datetime.datetime.now()
    m = re.search(r'^=== (\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}) gui ===$', log1, re.M)
    check('r1_header_local', bool(m), m.group(1) if m else None)
    if m:
        dt = datetime.datetime.strptime(m.group(1), '%Y-%m-%d %H:%M:%S')
        check('r1_header_within_3min_of_local', abs((now_local - dt).total_seconds()) < 180, round((now_local - dt).total_seconds(), 1))
    check('r1_simple_no_level', ('[INFO]' not in log1 and '[DEBUG]' not in log1 and '[WARN]' not in log1), None)
    check('r1_simple_has_startup', 'DroidExtend v3.1.0 启动' in log1, None)
    check('r1_simple_no_shell_debug', ('dx-shell stage' not in log1 and 'webview built' not in log1 and 'tray icon ready' not in log1), None)
    snap(hwnd, 'r1_01_main_simple')
    h.activate(hwnd); click_gear(hwnd); click_boot_nav(hwnd); snap(hwnd, 'r1_02_boot_off')
    click_log_toggle(hwnd)
    time.sleep(0.8)
    s = h.read_settings(DATA)
    check('r1_toggle_on_settings_true', s.get('log_verbose') is True, s.get('log_verbose'))
    log_on = c.readlog(DATA)
    check('r1_toggle_on_log', '已开启完整日志（包含诊断与鼠标绘制细节）。' in log_on, None)
    check('r1_toggle_on_log_has_level', '[INFO] 已开启完整日志' in log_on, None)
    snap(hwnd, 'r1_03_boot_on')
    click_done(hwnd)
    # start streaming in verbose mode
    h.clk(hwnd, 1089, 281, 1.0)
    c.wait_log(DATA, [r'first frame rendered'], timeout=45)
    t0 = time.time()
    while time.time() - t0 < 18:
        log_v = c.readlog(DATA)
        if c.parse_host_stats(log_v): break
        time.sleep(0.6)
    log_v = c.readlog(DATA)
    check('r1_verbose_stream_started', ('=== 投屏已开始' in log_v and 'first frame rendered' in log_v), None)
    check('r1_verbose_has_info_level', '[INFO]' in log_v, None)
    check('r1_verbose_has_decoder_details', ('手机: decoder candidates' in log_v and '手机: decoder configured' in log_v), None)
    check('r1_mirror_no_native_expected', ('  [native]' not in log_v), None)
    check('r1_stream_stats', bool(c.parse_host_stats(log_v)), c.parse_host_stats(log_v)[-1] if c.parse_host_stats(log_v) else None)
    snap(hwnd, 'r1_04_streaming_verbose')
    # toggle off while streaming
    h.activate(hwnd); click_gear(hwnd); click_boot_nav(hwnd); snap(hwnd, 'r1_05_boot_before_off')
    before_off_len = len(c.readlog(DATA))
    click_log_toggle(hwnd)
    time.sleep(0.8)
    s = h.read_settings(DATA)
    check('r1_toggle_off_settings_false', s.get('log_verbose') is False, s.get('log_verbose'))
    log_after = c.readlog(DATA)
    check('r1_toggle_off_log', '已关闭完整日志，恢复简洁日志输出。' in log_after[before_off_len:], None)
    mark = log_after.find('已关闭完整日志，恢复简洁日志输出。')
    t0 = time.time()
    while time.time() - t0 < 18:
        cur = c.readlog(DATA)
        tail = cur[mark:] if mark >= 0 else cur
        if c.parse_host_stats(tail): break
        time.sleep(0.6)
    tail = c.readlog(DATA)[mark:]
    check('r1_off_tail_no_native', ('  [native]' not in tail and 'pointer shape:' not in tail), [l for l in tail.splitlines() if '  [native]' in l][:2])
    check('r1_off_tail_no_level', ('[INFO]' not in tail and '[DEBUG]' not in tail), [l for l in tail.splitlines() if '[INFO]' in l][:2])
    snap(hwnd, 'r1_06_boot_off_again')
    mark = len(c.readlog(DATA))
    click_done(hwnd)
    ok_stop, _ = c.stop_stream_click(hwnd, DATA)
    check('r1_stop_ok', ok_stop)
    tail2 = c.readlog(DATA)[mark:]
    check('r1_off_tail_has_regular_stop', ('gdigrab 采集已停止' in tail2 and '会话已停止' in tail2), [l for l in tail2.splitlines() if '停止' in l][-4:])
    check('r1_off_tail_no_level_after_stop', ('[INFO]' not in tail2 and '[DEBUG]' not in tail2), [l for l in tail2.splitlines() if '[INFO]' in l][:2])
    gq = c.graceful_quit(proc, hwnd, DATA)
    check('r1_exit_0', gq.get('exit_code') == 0, gq)
    final_log = c.readlog(DATA)
    final_tail = final_log[mark:] if mark >= 0 else final_log
    check('r1_cleanup_complete', '收尾完成' in final_log, [l for l in final_log.splitlines() if '收尾' in l][-2:])
    check('r1_final_no_level', ('[INFO]' not in final_tail and '[DEBUG]' not in final_tail), [l for l in final_tail.splitlines() if '[INFO]' in l][:2])
    # ---- run 2: start with log_verbose=true (persisted / pre-set) ----
    shutil.copy2(os.path.join(DATA, 'DroidExtend.log'), os.path.join(OUT, 'r1.log'))
    c.prepare_data_dir(DATA2, {'mode':'mirror','fps':60,'touch':False,'close_action':'quit','log_verbose':True,'notify':False})
    proc2 = c.launch_gui(DATA2)
    hwnd2 = h.find_pid_window(proc2.pid, timeout=25)
    check('r2_window_appeared', bool(hwnd2))
    if hwnd2:
        c.wait_log(DATA2, [r'DroidExtend v3\.1\.0 启动'], timeout=20)
        time.sleep(1.0)
        log2 = c.readlog(DATA2)
        check('r2_verbose_from_start_debug', '[DEBUG] dx-shell stage 7 starting' in log2, None)
        check('r2_verbose_startup_info', '[INFO] DroidExtend v3.1.0 启动' in log2, None)
        snap(hwnd2, 'r2_01_verbose_startup')
        gq2 = c.graceful_quit(proc2, hwnd2, DATA2)
        shutil.copy2(os.path.join(DATA2, 'DroidExtend.log'), os.path.join(OUT, 'r2.log'))
        check('r2_exit_0', gq2.get('exit_code') == 0, gq2)
    res['checks'] = CHECKS; res['pass'] = sum(1 for v in CHECKS.values() if v); res['total'] = len(CHECKS)
    with open(os.path.join(OUT, 'verbose.json'), 'w', encoding='utf-8') as f: json.dump(res, f, ensure_ascii=False, indent=2)
    print('SUMMARY %d/%d' % (res['pass'], res['total']))
if __name__ == '__main__': main()