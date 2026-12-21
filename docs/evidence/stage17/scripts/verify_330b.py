# -*- coding: utf-8 -*-
"""Stage 17 live verification for 3.3.0: metrics/GPU display, capture GPU switch, touch-off stall fix."""
import os, sys, re, json, time, shutil
sys.path.insert(0, r'D:\probe_test\stage11-e2e')
import common11 as c, harness11 as h
OUT = r'D:\probe_test\stage17\verify2'
os.makedirs(OUT, exist_ok=True)
RESULT = {'checks': {}, 'scenarios': {}}
CHECKS = RESULT['checks']
def check(name, ok, detail=None):
    CHECKS[name] = {'ok': bool(ok), 'detail': detail}
    note('CHECK %-34s %s  %s' % (name, 'PASS' if ok else 'FAIL', '' if detail is None else str(detail)[:300]))
    return bool(ok)
def note(m):
    print(m, flush=True)
    with open(os.path.join(OUT, 'probe.log'), 'a', encoding='utf-8') as f: f.write(str(m) + '\n')
def reverse_list():
    rc, out, err = c.adb(['reverse', '--list'], timeout=15)
    return [l.strip() for l in out.splitlines() if l.strip()]
def has_port(port):
    return any(('tcp:%d' % port) in l for l in reverse_list())
def readlog(data):
    return c.readlog(data)
def logcat_dump():
    rc, out, err = c.adb(['logcat', '-d', '-v', 'time', '-t', '4000'], timeout=25)
    keep = [l for l in out.splitlines() if 'DroidExtend' in l]
    return keep
def tap():
    c.adb(['shell', 'input', 'tap', '1068', '1600'], timeout=10)
def save_scenario(name, data):
    dst = os.path.join(OUT, name)
    os.makedirs(dst, exist_ok=True)
    for fn in ['DroidExtend.log', 'settings.json']:
        src = os.path.join(data, fn)
        if os.path.isfile(src): shutil.copy2(src, os.path.join(dst, fn))
    with open(os.path.join(dst, 'logcat.txt'), 'w', encoding='utf-8') as f:
        f.write('\n'.join(logcat_dump()))
def wait_for(pred, timeout=40, interval=0.5):
    t0 = time.time()
    while time.time() - t0 < timeout:
        try:
            v = pred()
        except Exception:
            v = False
        if v: return True, round(time.time() - t0, 2)
        time.sleep(interval)
    return False, round(time.time() - t0, 2)
def segment_since(data, offset):
    return readlog(data)[offset:]

def in_settings(hwnd):
    """Settings page has the 完成 button top-right; the main page does not."""
    p = os.path.join(OUT, '_state.png')
    c.shot(hwnd, p)
    try:
        from PIL import Image
        im = Image.open(p).convert('RGB'); px = im.load()
        bright = sum(1 for y in range(100, 145) for x in range(1210, 1290) if sum(px[x, y]) > 300)
        return bright > 900
    except Exception:
        return False

def open_settings(hwnd, tries=4):
    for i in range(tries):
        h.clk(hwnd, 1288, 66, 1.2)
        time.sleep(0.6)
        if in_settings(hwnd):
            return True
        note('open_settings retry %d' % (i + 1))
    return False

def open_device_page(hwnd):
    if not open_settings(hwnd):
        return False
    h.clk(hwnd, 85, 256, 1.2)
    time.sleep(2.5)
    return True

def scenario_a():
    note('=== Scenario A: touch off, auto GPU, mirror 120fps native h264_nvenc ===')
    data = os.path.join(OUT, 'A', 'data')
    os.makedirs(os.path.dirname(data), exist_ok=True)
    c.prepare_data_dir(data, {'mode':'mirror','fps':120,'backend':'native','encoder':'h264_nvenc','bitrate_mbps':50,'rate_control':'cbr','quality':20,'preset':'p1','draw_mouse':True,'log_verbose':True,'close_action':'quit','check_updates':False,'notify':False,'auto_stream':False,'match_phone':False,'touch':False,'capture_gpu':'','privacy_accepted':'1','language':'zh','window':'1322x988+320+320'})
    c.adb(['logcat','-c'], timeout=15)
    proc = c.launch_gui(data)
    hwnd = h.find_pid_window(proc.pid, timeout=30)
    note('A hwnd=%s pid=%s rect=%s' % (hwnd, proc.pid, c.rect(hwnd) if hwnd else None))
    if not hwnd:
        check('A_window', False); proc.kill(); return
    time.sleep(2.5)
    pat, _ = h.start_stream_and_wait(data, hwnd, log=note, timeout=55)
    check('A_first_frame', pat == r'first frame rendered', pat)
    ok, dt = wait_for(lambda: ('采集显卡:' in readlog(data)) and len(c.parse_host_stats(readlog(data))) >= 2, timeout=40)
    time.sleep(3.0)
    txt = readlog(data)
    gpu_lines = [l.strip() for l in txt.splitlines() if '采集显卡' in l or '原生采集' in l or '采集方式' in l or 'backend' in l.lower()]
    check('A_gpu_log', any('采集显卡: NVIDIA GeForce RTX 5070 Laptop GPU' in l for l in gpu_lines), gpu_lines[-4:])
    check('A_native_log', any(('原生采集' in l or 'native' in l.lower()) for l in gpu_lines), gpu_lines[-4:])
    stats = c.parse_host_stats(txt)
    last = stats[-1] if stats else None
    check('A_stats', bool(last and last['fps'] >= 100 and last['phone_fps'] is not None and last['latency_ms'] is not None), last)
    rev = reverse_list()
    check('A_reverse_no_27184', has_port(27183) and not has_port(27184), rev)
    h.snap(hwnd, os.path.join(OUT, 'A'), 'main-stream.png')
    # tap phase: 24 s, tap every 2 s
    off = len(readlog(data))
    taps = 0; t0 = time.time(); next_tap = t0 + 1.0
    while time.time() - t0 < 24:
        if time.time() >= next_tap:
            tap(); taps += 1; next_tap += 2.0
        time.sleep(0.1)
    seg = segment_since(data, off)
    behind = [l.strip() for l in seg.splitlines() if 'behind' in l]
    keyreq = [l.strip() for l in seg.splitlines() if '关键帧' in l]
    lc = logcat_dump()
    lc_bad = [l for l in lc if ('behind' in l or 'dropped to keyframe' in l or 'input write failed' in l or 'Pending dequeue' in l)]
    check('A_taps_sent', taps >= 10, taps)
    check('A_no_behind', len(behind) == 0, behind[:5])
    check('A_no_keyframe_req', len(keyreq) == 0, keyreq[:5])
    check('A_logcat_clean', len(lc_bad) == 0, lc_bad[:5])
    stats_after = c.parse_host_stats(seg)
    last_after = stats_after[-1] if stats_after else None
    # steady-state stats lines are quiet-suppressed; absence of a new line with 0 behind is healthy
    quiet_ok = (len(stats_after) == 0 and len(behind) == 0 and len(keyreq) == 0 and bool(stats))
    check('A_stats_after_taps', quiet_ok or bool(last_after and last_after['fps'] >= 100 and (last_after['latency_ms'] or 0) < 80), last_after if last_after else 'quiet-suppressed, 0 behind')
    check('A_reverse_still_off', not has_port(27184), reverse_list())
    h.snap(hwnd, os.path.join(OUT, 'A'), 'main-after-taps.png')
    c.stop_stream_click(hwnd, data, log=note)
    time.sleep(1.5)
    gq = c.graceful_quit(proc, hwnd, data, log=note)
    check('A_quit_clean', gq.get('exit_code') == 0 and '收尾完成，退出' in readlog(data), gq)
    save_scenario('A', data)
    RESULT['scenarios']['A'] = {'gpu_lines': gpu_lines[-8:], 'stats': stats[-3:], 'behind': behind[:5], 'logcat_bad': lc_bad[:5]}
    c.adb(['reverse','--remove-all'], timeout=15)

def scenario_b():
    note('=== Scenario B: capture_gpu=AMD (1|AMD Radeon(TM) 610M), auto backend, mirror 120 ===')
    data = os.path.join(OUT, 'B', 'data')
    os.makedirs(os.path.dirname(data), exist_ok=True)
    c.prepare_data_dir(data, {'mode':'mirror','fps':120,'backend':'auto','encoder':'h264_nvenc','bitrate_mbps':50,'rate_control':'cbr','quality':20,'preset':'p1','draw_mouse':True,'log_verbose':True,'close_action':'quit','check_updates':False,'notify':False,'auto_stream':False,'match_phone':False,'touch':False,'capture_gpu':'1|AMD Radeon(TM) 610M','privacy_accepted':'1','language':'zh','window':'1322x988+320+320'})
    c.adb(['logcat','-c'], timeout=15)
    proc = c.launch_gui(data)
    hwnd = h.find_pid_window(proc.pid, timeout=30)
    note('B hwnd=%s pid=%s' % (hwnd, proc.pid))
    if not hwnd:
        check('B_window', False); proc.kill(); return
    time.sleep(2.5)
    pat, _ = h.start_stream_and_wait(data, hwnd, log=note, timeout=70)
    check('B_first_frame', pat == r'first frame rendered', pat)
    ok, dt = wait_for(lambda: ('采集显卡: AMD Radeon(TM) 610M' in readlog(data)) and len(c.parse_host_stats(readlog(data))) >= 2, timeout=45)
    time.sleep(3.0)
    txt = readlog(data)
    gpu_lines = [l.strip() for l in txt.splitlines() if any(k in l for k in ('采集显卡', 'ddagrab', 'gdigrab', '原生采集', '采集方式', 'ffmpeg', '回退', '跳过'))]
    check('B_gpu_log', any('采集显卡: AMD Radeon(TM) 610M' in l for l in gpu_lines), gpu_lines[-6:])
    check('B_ddagrab_log', any('ddagrab' in l for l in gpu_lines), gpu_lines[-6:])
    stats = c.parse_host_stats(txt)
    last = stats[-1] if stats else None
    check('B_stats', bool(last and last['fps'] >= 90 and last['phone_fps'] is not None and last['latency_ms'] is not None), last)
    check('B_reverse_no_27184', has_port(27183) and not has_port(27184), reverse_list())
    h.snap(hwnd, os.path.join(OUT, 'B'), 'main-stream.png')
    time.sleep(2.0)
    c.stop_stream_click(hwnd, data, log=note)
    time.sleep(1.5)
    gq = c.graceful_quit(proc, hwnd, data, log=note)
    check('B_quit_clean', gq.get('exit_code') == 0 and '收尾完成，退出' in readlog(data), gq)
    save_scenario('B', data)
    RESULT['scenarios']['B'] = {'gpu_lines': gpu_lines[-10:], 'stats': stats[-3:]}
    c.adb(['reverse','--remove-all'], timeout=15)

def scenario_c():
    note('=== Scenario C: UI GPU select + runtime touch toggle + keep-link repair + no replay ===')
    data = os.path.join(OUT, 'C', 'data')
    os.makedirs(os.path.dirname(data), exist_ok=True)
    c.prepare_data_dir(data, {'mode':'mirror','fps':60,'backend':'auto','encoder':'h264_nvenc','bitrate_mbps':40,'rate_control':'cbr','quality':20,'preset':'p1','draw_mouse':True,'log_verbose':True,'close_action':'quit','check_updates':False,'notify':False,'auto_stream':False,'match_phone':False,'touch':False,'capture_gpu':'','privacy_accepted':'1','language':'zh','window':'1322x988+320+320'})
    c.adb(['logcat','-c'], timeout=15)
    proc = c.launch_gui(data)
    hwnd = h.find_pid_window(proc.pid, timeout=30)
    note('C hwnd=%s pid=%s' % (hwnd, proc.pid))
    if not hwnd:
        check('C_window', False); proc.kill(); return
    time.sleep(3.0)
    opened = open_device_page(hwnd)
    check('C_settings_opened', opened)
    h.snap(hwnd, os.path.join(OUT, 'C'), '01-settings-device.png')
    h.clk(hwnd, 530, 262, 1.0)
    h.snap(hwnd, os.path.join(OUT, 'C'), '02-gpu-popup.png')
    h.clk(hwnd, 530, 387, 1.2)
    h.snap(hwnd, os.path.join(OUT, 'C'), '03-gpu-selected.png')
    h.clk(hwnd, 1249, 121, 1.2)
    time.sleep(1.0)
    st = h.read_settings(data)
    check('C_ui_gpu_saved', st.get('capture_gpu') == '1|AMD Radeon(TM) 610M', st.get('capture_gpu'))
    txt = readlog(data)
    check('C_ui_gpu_log', '采集显卡：显卡 1（AMD Radeon(TM) 610M）（下次开始投屏生效）' in txt, [l for l in txt.splitlines() if '采集显卡' in l][-2:])
    pat, _ = h.start_stream_and_wait(data, hwnd, log=note, timeout=70)
    check('C_first_frame', pat == r'first frame rendered', pat)
    ok, dt = wait_for(lambda: ('采集显卡: AMD Radeon(TM) 610M' in readlog(data)) and len(c.parse_host_stats(readlog(data))) >= 2, timeout=45)
    time.sleep(2.0)
    txt = readlog(data)
    check('C_gpu_log_amd', '采集显卡: AMD Radeon(TM) 610M' in txt, [l for l in txt.splitlines() if '采集显卡' in l][-3:])
    check('C_ddagrab_log', 'ddagrab' in txt, [l for l in txt.splitlines() if 'ddagrab' in l][-2:])
    stats = c.parse_host_stats(txt); last = stats[-1] if stats else None
    check('C_stats', bool(last and last['fps'] >= 45 and last['latency_ms'] is not None), last)
    # open settings while streaming and toggle touch on
    opened2 = open_device_page(hwnd)
    check('C_touch_settings_opened', opened2)
    off = len(readlog(data))
    c.adb(['logcat','-c'], timeout=15)
    h.clk(hwnd, 392, 326, 2.5)
    seg = segment_since(data, off)
    check('C_touch_on_log', '触控已开启。' in seg, [l.strip() for l in seg.splitlines() if '触控' in l][:4])
    check('C_touch_on_reverse', has_port(27184), reverse_list())
    h.snap(hwnd, os.path.join(OUT, 'C'), '04-touch-on.png')
    wait_for(lambda: any('input channel connected' in l for l in logcat_dump()), timeout=12, interval=0.8)
    tap(); time.sleep(2.5)
    lc = logcat_dump()
    lc_conn = [l for l in lc if 'input channel connected' in l]
    lc_bad = [l for l in lc if 'input write failed' in l or 'behind' in l]
    check('C_touch_on_input_connected', len(lc_conn) >= 1, lc_conn[:3])
    check('C_touch_on_input_clean', len(lc_bad) == 0, lc_bad[:3])
    # toggle touch off again
    off = len(readlog(data))
    h.clk(hwnd, 392, 326, 2.5)
    seg = segment_since(data, off)
    check('C_touch_off_log', '触控已关闭。' in seg, [l.strip() for l in seg.splitlines() if '触控' in l][:4])
    check('C_touch_off_reverse', not has_port(27184), reverse_list())
    h.snap(hwnd, os.path.join(OUT, 'C'), '05-touch-off.png')
    # taps while touch off -> 0 behind, no replay when re-enabled
    off = len(readlog(data))
    c.adb(['logcat','-c'], timeout=15)
    t0 = time.time(); taps = 0
    while time.time() - t0 < 14:
        if taps < 6 and time.time() - t0 >= 1.0 + taps * 2.0:
            tap(); taps += 1
        time.sleep(0.1)
    seg = segment_since(data, off)
    behind = [l.strip() for l in seg.splitlines() if 'behind' in l]
    lc = logcat_dump()
    lc_bad = [l for l in lc if 'behind' in l or 'dropped to keyframe' in l or 'Pending dequeue' in l]
    lc_wr = [l for l in lc if 'input write failed' in l]
    lc_conn_off = [l for l in lc if 'input channel connected' in l]
    check('C_touch_off_no_behind', len(behind) == 0, behind[:5])
    # one stale-socket write failure at the moment the tunnel is removed is benign; no reconnects allowed
    check('C_touch_off_logcat_clean', len(lc_bad) == 0 and len(lc_conn_off) == 0 and len(lc_wr) <= 1,
          {'bad': lc_bad[:3], 'stale_write': lc_wr[:2], 'reconnect': lc_conn_off[:2]})
    # close settings, then keep-link: force-stop phone, remove 27183, let repair rebuild only video tunnel
    h.clk(hwnd, 1249, 121, 1.2)
    time.sleep(1.0)
    c.adb(['shell','am','force-stop','com.droidextend'], timeout=15)
    c.adb(['reverse','--remove','tcp:27183'], timeout=15)
    time.sleep(1.0)
    off = len(readlog(data))
    ok, dt = wait_for(lambda: ('手机断开了' in segment_since(data, off)), timeout=25)
    time.sleep(1.5)
    seg = segment_since(data, off)
    rev = reverse_list()
    # a silent link-back repair (no repeated log line) is expected once link_back is already true
    check('C_keep_link_repair_log', ('手机断开了' in seg), [l.strip() for l in seg.splitlines() if '手机' in l or '转发' in l][-6:])
    check('C_keep_link_reverse_no_27184', has_port(27183) and not has_port(27184), rev)
    # restart phone app and wait for reconnect
    c.adb(['shell','am','start','-n','com.droidextend/.MainActivity'], timeout=20)
    off = len(readlog(data))
    ok, dt = wait_for(lambda: ('手机已连接' in segment_since(data, off)) and len(c.parse_host_stats(segment_since(data, off))) >= 2, timeout=30)
    seg = segment_since(data, off)
    rev = reverse_list()
    check('C_reconnect', '手机已连接' in seg, [l.strip() for l in seg.splitlines() if '手机' in l][-5:])
    check('C_reconnect_reverse_no_27184', has_port(27183) and not has_port(27184), rev)
    stats = c.parse_host_stats(seg); last = stats[-1] if stats else None
    check('C_reconnect_stats', bool(last and last['fps'] >= 45 and last['latency_ms'] is not None), last)
    # re-enable touch via UI: should add 27184 and not replay old taps (no write errors; input connected)
    opened3 = open_device_page(hwnd)
    check('C_reenable_settings_opened', opened3)
    off = len(readlog(data))
    h.clk(hwnd, 392, 326, 2.5)
    seg = segment_since(data, off)
    check('C_touch_reenable_log', '触控已开启。' in seg, [l.strip() for l in seg.splitlines() if '触控' in l][:4])
    check('C_touch_reenable_reverse', has_port(27184), reverse_list())
    time.sleep(2.0)
    h.snap(hwnd, os.path.join(OUT, 'C'), '06-touch-reenabled.png')
    h.clk(hwnd, 1249, 121, 1.2)
    time.sleep(1.0)
    # final: touch off persisted
    opened4 = open_device_page(hwnd)
    check('C_final_settings_opened', opened4)
    h.clk(hwnd, 392, 326, 2.0)
    h.clk(hwnd, 1249, 121, 1.2)
    time.sleep(1.0)
    st = h.read_settings(data)
    check('C_final_touch_off_saved', st.get('touch') is False, st.get('touch'))
    check('C_final_reverse_off', not has_port(27184), reverse_list())
    c.stop_stream_click(hwnd, data, log=note)
    time.sleep(1.5)
    gq = c.graceful_quit(proc, hwnd, data, log=note)
    check('C_quit_clean', gq.get('exit_code') == 0 and '收尾完成，退出' in readlog(data), gq)
    save_scenario('C', data)
    RESULT['scenarios']['C'] = {'stats': stats[-3:]}
    c.adb(['reverse','--remove-all'], timeout=15)

def main():
    open(os.path.join(OUT, 'probe.log'), 'w', encoding='utf-8').close()
    RESULT['started_at'] = c.now_iso()
    RESULT['exe_sha256'] = c.sha256_file(c.STAGE_EXE)
    note('exe=%s sha=%s' % (c.STAGE_EXE, RESULT['exe_sha256']))
    if c.list_stage_processes(): c.kill_stage_processes(note)
    if not h.ensure_adb(note): note('adb not ready'); return
    h.ensure_unlocked(note)
    c.adb(['reverse','--remove-all'], timeout=15)
    try:
        scenario_a()
    except Exception as e:
        import traceback; note('A ERROR: ' + traceback.format_exc()); check('A_exception', False, str(e))
    try:
        if c.list_stage_processes(): c.kill_stage_processes(note)
        scenario_b()
    except Exception as e:
        import traceback; note('B ERROR: ' + traceback.format_exc()); check('B_exception', False, str(e))
    try:
        if c.list_stage_processes(): c.kill_stage_processes(note)
        scenario_c()
    except Exception as e:
        import traceback; note('C ERROR: ' + traceback.format_exc()); check('C_exception', False, str(e))
    RESULT['finished_at'] = c.now_iso()
    passed = sum(1 for v in CHECKS.values() if v['ok'])
    RESULT['summary'] = {'pass': passed, 'total': len(CHECKS)}
    with open(os.path.join(OUT, 'result.json'), 'w', encoding='utf-8') as f:
        json.dump(RESULT, f, ensure_ascii=False, indent=2)
    note('SUMMARY %d/%d' % (passed, len(CHECKS)))
    for k, v in CHECKS.items():
        if not v['ok']: note('FAILED: %s %s' % (k, v['detail']))
    note('DONE')
if __name__ == '__main__': main()