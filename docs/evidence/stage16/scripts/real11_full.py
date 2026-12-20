# -*- coding: utf-8 -*-
"""Comprehensive real-device GUI test rounds for DroidExtend 3.0.1 (stage 11).

Covers: mirror picture correctness (full desktop, no crop/zoom), fps 60/30/120,
touch gestures (tap/double/long-press/drag), runtime touch toggle, start/stop/restart,
auto stream (--stream), settings pages/about/manual/notify/close-ask, MINOR-1 autostart.
"""
import os, sys, time, json, re, subprocess, argparse
sys.path.insert(0, r'D:\probe_test\stage11-e2e')
import common11 as c
import harness11 as h
from PIL import Image, ImageGrab

E2E = r'D:\probe_test\stage11-e2e'
OUT_ROOT = os.path.join(E2E, 'evidence', 'real-full')
SAFE_RECT = (1700, 180, 760, 1080)
PHONE_W, PHONE_H = 3200, 2136
DESKTOP_W, DESKTOP_H = 2560, 1600

def now(): return time.strftime('%Y-%m-%d %H:%M:%S')
def log(msg): print('[%s] %s' % (now(), msg), flush=True)

def ck(res, name, val, detail=None):
    res['checks'][name] = bool(val)
    log('  %-44s %s %s' % (name, 'PASS' if val else 'FAIL', '' if detail is None else detail))
    return bool(val)

def phone_green_bbox(outdir, name):
    info = h.phone_screencap(outdir, name)
    bb = h.green_bbox(info['path'])
    exp = h.expected_green_bbox(info['size'], desktop=(DESKTOP_W, DESKTOP_H), safe=SAFE_RECT)
    ok = False; diffs = None
    if bb:
        diffs = {k: round(bb[k] - exp[k], 1) for k in ('left', 'top', 'right', 'bottom')}
        ok = all(abs(diffs[k]) <= 30 for k in ('left', 'top', 'right', 'bottom'))
    info['green_bbox'] = bb
    info['expected_bbox'] = {k: round(exp[k], 1) for k in ('left', 'top', 'right', 'bottom')}
    info['bbox_diffs'] = diffs
    info['bbox_ok'] = ok
    return info

def phone_to_desktop(px, py):
    scale = min(PHONE_W / float(DESKTOP_W), PHONE_H / float(DESKTOP_H))
    cw = DESKTOP_W * scale; ch = DESKTOP_H * scale
    bar = (PHONE_H - ch) / 2.0; x0 = (PHONE_W - cw) / 2.0
    nx = (px - x0) / cw; ny = (py - bar) / ch
    return round(nx * (DESKTOP_W - 1)), round(ny * (DESKTOP_H - 1))

def adb_shell(s):
    rc, out = h.adb('shell', s)
    return rc, out

def tap(px, py, wait=1.3):
    adb_shell('input tap %d %d' % (px, py))
    time.sleep(wait)

def safe_snapshot():
    return len(h.safe_events())

def wait_event(since_idx, kind, exp=None, tol=14, timeout=4.0):
    t0 = time.time()
    while time.time() - t0 < timeout:
        for e in h.safe_events()[since_idx:]:
            if e.get('event') != kind: continue
            if exp is None: return e
            if abs(e['screen_x'] - exp[0]) <= tol and abs(e['screen_y'] - exp[1]) <= tol:
                return e
        time.sleep(0.15)
    return None

def wait_cursor(exp, tol=10, timeout=4.0):
    t0 = time.time(); last = None
    while time.time() - t0 < timeout:
        last = h.cursor_pos()
        if abs(last[0] - exp[0]) <= tol and abs(last[1] - exp[1]) <= tol:
            return last, True
        time.sleep(0.12)
    return last, False

def events_after(since_idx):
    return h.safe_events()[since_idx:]

def start_and_wait(data_dir, hwnd, since=0, timeout=55):
    h.clk(hwnd, 1089, 281, 0.8)
    pat, text = c.wait_log(data_dir, [r'first frame rendered', r'投屏失败', r'开始失败', r'启动失败', r'连接失败', r'启动超时'], timeout=timeout, since=since)
    return pat, text

def stream_checks(res, outdir, data_dir, hwnd, fps, tag, shots=True, wait_s=5.0):
    text = c.readlog(data_dir)
    ck(res, tag + '_log_start_line', ('=== 投屏已开始：mirror %dx%d@%d' % (DESKTOP_W, DESKTOP_H, fps)) in text)
    ck(res, tag + '_log_original_res_note', '按被镜像显示器原始分辨率 2560x1600 输出' in text)
    ck(res, tag + '_log_gdigrab_size', ('gdigrab 采集已开始 2560x1600@%d' % fps) in text)
    ck(res, tag + '_log_phone_connected', '手机已连接' in text)
    ck(res, tag + '_log_first_frame', 'first frame rendered' in text)
    ck(res, tag + '_log_touch_listen', '触摸通道监听 127.0.0.1:27184' in text)
    # Stats print about every 10 s and phone perf every 5 reports; poll until both
    # have appeared (or the deadline passes) instead of sleeping a fixed time.
    t_end = time.time() + max(wait_s, 18.0)
    stats = []; perf = []; lines = []
    while time.time() < t_end:
        text = c.readlog(data_dir)
        stats = c.parse_host_stats(text)
        lines, perf = h.perf_from_logcat()
        if stats and perf and time.time() - t_end > -8.0:
            break
        time.sleep(1.0)
    time.sleep(1.0)
    text = c.readlog(data_dir)
    stats = c.parse_host_stats(text)
    res['evidence'][tag + '_host_stats'] = stats[-6:]
    if stats:
        last = stats[-1]
        res['evidence'][tag + '_last_stat'] = last
        ck(res, tag + '_capture_fps', last['fps'] >= int(fps * 0.82), 'cap=%d target=%d' % (last['fps'], fps))
        if last.get('phone_display_fps') is not None:
            ck(res, tag + '_phone_display_fps', last['phone_display_fps'] >= int(fps * 0.75), 'disp=%s' % last['phone_display_fps'])
            ck(res, tag + '_latency_bounded', last['latency_ms'] <= max(45, int(600 / max(fps, 1))), 'lat=%sms' % last['latency_ms'])
            ck(res, tag + '_bitrate_positive', last['mbps'] >= 0.2, 'mbps=%s' % last['mbps'])
    else:
        ck(res, tag + '_host_stats_present', False)
    res['evidence'][tag + '_perf'] = perf[-4:]
    if perf:
        p = perf[-1]
        res['evidence'][tag + '_last_perf'] = p
        ck(res, tag + '_phone_perf_fps', p['fps'] >= fps * 0.75, 'fps=%s' % p['fps'])
        if p.get('p50') is not None:
            ck(res, tag + '_phone_perf_p50', p['p50'] <= max(45, int(600 / max(fps, 1))), 'p50=%s p90=%s max=%s' % (p['p50'], p.get('p90'), p.get('max')))
    else:
        ck(res, tag + '_phone_perf_present', False, 'lines=%d' % len(lines))
    if shots:
        p = os.path.join(outdir, tag + '_phone.png')
        info = phone_green_bbox(outdir, tag + '_phone.png')
        res['evidence'][tag + '_phone_shot'] = info
        ck(res, tag + '_phone_landscape', info['size'] == [PHONE_W, PHONE_H], str(info['size']))
        ck(res, tag + '_phone_nonblank', info.get('nonblank'))
        ck(res, tag + '_phone_full_frame_bbox', info['bbox_ok'], 'diffs=%s' % (info['bbox_diffs'],))
        desk = h.full_screen_shot(outdir, tag + '_desktop.png')
        res['evidence'][tag + '_desktop_shot'] = desk
        res['evidence'][tag + '_window_shot'] = h.snap(hwnd, outdir, tag + '_window.png')
    return text

def graceful_quit_and_check(res, proc, hwnd, data_dir, tag, timeout=15):
    code, elapsed = None, None
    if hwnd and c.user32.IsWindow(hwnd):
        c.user32.PostMessageW(hwnd, 0x0010, 0, 0)
    t0 = time.time()
    while time.time() - t0 < timeout:
        if proc.poll() is not None:
            code = proc.returncode; elapsed = round(time.time() - t0, 2); break
        time.sleep(0.2)
    if code is None and hwnd and c.user32.IsWindow(hwnd):
        h.clk(hwnd, 1322 // 2 + 182, 988 // 2 + 83, 0.8)
        t0 = time.time()
        while time.time() - t0 < 8:
            if proc.poll() is not None:
                code = proc.returncode; elapsed = round(time.time() - t0, 2); break
            time.sleep(0.2)
    leftovers = c.list_stage_processes()
    ck(res, tag + '_exit_code_0', code == 0, 'code=%s in %ss' % (code, elapsed))
    ck(res, tag + '_no_leftover_process', len(leftovers) == 0, str([p['pid'] for p in leftovers]))
    if code is None:
        for p in leftovers:
            c.run_cmd(['taskkill', '/F', '/PID', str(p['pid']), '/T'], timeout=15)
        try: proc.kill()
        except Exception: pass
    return code

def prep_common(log=log):
    c.kill_stage_processes(log=log)
    h.ensure_adb(log)
    h.device_status(log)
    h.ensure_unlocked(log)
    c.logcat_clear()

def cleanup_safe(safe_proc):
    if safe_proc is not None:
        try: safe_proc.terminate()
        except Exception: pass
        try: safe_proc.wait(timeout=5)
        except Exception: pass

# ------------------------------------------------------------------ mirror rounds
def phase_mirror(fps, gestures=False, toggle=False):
    tag = 'mirror%d' % fps
    outdir = os.path.join(OUT_ROOT, tag); os.makedirs(outdir, exist_ok=True)
    data_dir = os.path.join(E2E, 'staging', 'data-full-%s' % tag)
    res = {'phase': tag, 'fps': fps, 'started_at': c.now_iso(), 'checks': {}, 'evidence': {}}
    log('=== phase %s ===' % tag)
    prep_common()
    c.prepare_data_dir(data_dir, {'mode': 'mirror', 'fps': fps, 'touch': True, 'check_updates': False,
                                  'autostart': False, 'auto_stream': False, 'close_action': 'quit'})
    proc = c.launch_gui(data_dir)
    t0 = time.time()
    hwnd = c.find_window(timeout=20, pid=proc.pid)
    ck(res, tag + '_window_appeared', bool(hwnd), '%.2fs' % (time.time() - t0))
    if not hwnd:
        res['finished_at'] = c.now_iso(); c.write_json(os.path.join(outdir, tag + '.json'), res); return res
    h.activate(hwnd); time.sleep(0.8)
    res['evidence']['main_shot'] = h.snap(hwnd, outdir, tag + '_main.png')
    safe_proc, safe_ready = h.start_safe_target(log)
    res['evidence']['safe_ready'] = safe_ready
    try:
        pat, _ = start_and_wait(data_dir, hwnd, since=0, timeout=55)
        ck(res, tag + '_stream_started', pat == 'first frame rendered', str(pat))
        if pat == 'first frame rendered':
            c.wait_log(data_dir, [r'触摸通道已连接'], timeout=10)
            stream_checks(res, outdir, data_dir, hwnd, fps, tag, wait_s=6.0 if fps >= 120 else 5.0)

            if gestures:
                log('  -- gestures --')
                safe_proc_ok = True
                # 1) taps inside safe window
                for i, (px, py) in enumerate([(2300, 640), (2500, 1000), (2750, 1240)]):
                    exp = phone_to_desktop(px, py)
                    n0 = safe_snapshot()
                    tap(px, py, 1.4)
                    ev = wait_event(n0, 'click', exp, tol=14, timeout=3.0)
                    cur, cok = wait_cursor(exp, tol=10, timeout=2.0)
                    res['evidence']['tap_%d' % i] = {'phone': [px, py], 'expected': exp, 'event': ev, 'cursor': cur, 'cursor_ok': cok}
                    ck(res, 'gesture_tap%d_event' % i, ev is not None, 'exp=%s got=%s' % (exp, ((ev or {}).get('screen_x'), (ev or {}).get('screen_y'))))
                    ck(res, 'gesture_tap%d_cursor' % i, cok, 'exp=%s cur=%s' % (exp, cur))
                # 2) tap outside safe window (lower-left desktop) proves full-frame mapping
                px, py = 300, 1900
                exp = phone_to_desktop(px, py)
                n0 = safe_snapshot()
                tap(px, py, 1.4)
                cur, cok = wait_cursor(exp, tol=10, timeout=2.5)
                evs = events_after(n0)
                res['evidence']['tap_outside'] = {'phone': [px, py], 'expected': exp, 'cursor': cur, 'cursor_ok': cok, 'events': evs}
                ck(res, 'gesture_tap_outside_cursor', cok, 'exp=%s cur=%s' % (exp, cur))
                ck(res, 'gesture_tap_outside_no_safe_event', len(evs) == 0, 'events=%d' % len(evs))
                # 3) double click
                px, py = 2600, 1068
                exp = phone_to_desktop(px, py)
                n0 = safe_snapshot()
                adb_shell('input tap %d %d; input tap %d %d' % (px, py, px, py))
                time.sleep(1.6)
                ev = wait_event(n0, 'dblclick', exp, tol=16, timeout=2.5)
                res['evidence']['double_click'] = {'phone': [px, py], 'expected': exp, 'event': ev, 'events': events_after(n0)}
                ck(res, 'gesture_double_click_event', ev is not None, 'exp=%s got=%s' % (exp, ((ev or {}).get('screen_x'), (ev or {}).get('screen_y'))))
                # 4) long press -> right click
                n0 = safe_snapshot()
                adb_shell('input swipe %d %d %d %d 900' % (px, py, px, py))
                time.sleep(1.8)
                ev = wait_event(n0, 'rclick', exp, tol=16, timeout=2.5)
                res['evidence']['long_press'] = {'phone': [px, py], 'expected': exp, 'event': ev, 'events': events_after(n0)}
                ck(res, 'gesture_long_press_rclick', ev is not None, 'exp=%s got=%s' % (exp, ((ev or {}).get('screen_x'), (ev or {}).get('screen_y'))))
                # 5) drag
                sx, sy, ex, ey = 2200, 800, 2800, 1200
                exp_s = phone_to_desktop(sx, sy); exp_e = phone_to_desktop(ex, ey)
                n0 = safe_snapshot()
                adb_shell('input swipe %d %d %d %d 700' % (sx, sy, ex, ey))
                time.sleep(1.8)
                evs = events_after(n0)
                rel = [e for e in evs if e.get('event') == 'release']
                rel_ok = any(abs(e['screen_x'] - exp_e[0]) <= 22 and abs(e['screen_y'] - exp_e[1]) <= 22 for e in rel)
                drags = [e for e in evs if e.get('event') == 'drag']
                res['evidence']['drag'] = {'start_phone': [sx, sy], 'end_phone': [ex, ey], 'expected_end': exp_e, 'release': rel, 'drag_count': len(drags)}
                ck(res, 'gesture_drag_release_end', rel_ok, 'exp=%s got=%s' % (exp_e, [(e['screen_x'], e['screen_y']) for e in rel]))
                ck(res, 'gesture_drag_motion', len(drags) >= 1, 'drag_events=%d' % len(drags))

            if toggle:
                log('  -- runtime touch toggle --')
                h.clk(hwnd, 1288, 66, 1.0)
                res['evidence']['settings_before_toggle'] = h.snap(hwnd, outdir, 'toggle_01_settings.png')
                h.clk(hwnd, 75, 258, 1.0)
                res['evidence']['device_before_toggle'] = h.snap(hwnd, outdir, 'toggle_02_device.png')
                s0 = h.read_settings(data_dir)
                ck(res, 'toggle_initial_touch_true', s0.get('touch') is True, str(s0.get('touch')))
                # tap baseline before toggling off
                exp = phone_to_desktop(2500, 1000)
                n0 = safe_snapshot(); tap(2500, 1000, 1.3)
                base_ev = wait_event(n0, 'click', exp, tol=14, timeout=2.5)
                ck(res, 'toggle_before_off_tap_works', base_ev is not None)
                # toggle OFF
                before = len(c.readlog(data_dir))
                h.clk(hwnd, 391, 273, 1.6)
                s1 = h.read_settings(data_dir)
                txt1 = c.readlog(data_dir)[before:]
                ck(res, 'toggle_off_settings_false', s1.get('touch') is False, str(s1.get('touch')))
                ck(res, 'toggle_off_gui_log', '触控已关闭。' in txt1)
                ck(res, 'toggle_off_session_log', '触摸控制已关闭（画面照旧，手机上的触摸不再控制电脑）' in txt1)
                res['evidence']['toggle_off_log'] = [l for l in txt1.splitlines() if '触' in l or 'touch' in l.lower()][-10:]
                res['evidence']['device_after_off'] = h.snap(hwnd, outdir, 'toggle_03_device_off.png')
                cur0 = h.cursor_pos(); n0 = safe_snapshot(); tap(2500, 1000, 1.6)
                cur1 = h.cursor_pos(); evs = events_after(n0)
                res['evidence']['tap_while_off'] = {'cursor_before': cur0, 'cursor_after': cur1, 'events': evs}
                ck(res, 'toggle_off_tap_no_safe_event', len(evs) == 0, 'events=%d' % len(evs))
                ck(res, 'toggle_off_cursor_unchanged', abs(cur1[0] - cur0[0]) <= 2 and abs(cur1[1] - cur0[1]) <= 2, 'before=%s after=%s' % (cur0, cur1))
                # toggle ON
                before = len(c.readlog(data_dir))
                h.clk(hwnd, 391, 273, 1.6)
                s2 = h.read_settings(data_dir)
                txt2 = c.readlog(data_dir)[before:]
                ck(res, 'toggle_on_settings_true', s2.get('touch') is True, str(s2.get('touch')))
                ck(res, 'toggle_on_gui_log', '触控已开启。' in txt2)
                ck(res, 'toggle_on_session_log', '触摸控制已开启（点按/拖动/双指滚动/双指轻点=右键）' in txt2)
                res['evidence']['device_after_on'] = h.snap(hwnd, outdir, 'toggle_04_device_on.png')
                # The Android client only notices the closed touch socket when it next writes:
                # the first tap after re-enabling is consumed to reconnect the channel, then
                # subsequent taps work. Send a warm-up tap, wait for the reconnect log, then tap.
                tap(2500, 1000, 0.8)
                c.wait_log(data_dir, [r'触摸通道已连接'], timeout=12, since=before)
                time.sleep(0.8)
                exp = phone_to_desktop(2500, 1000)
                n0 = safe_snapshot(); tap(2500, 1000, 1.3)
                ev = wait_event(n0, 'click', exp, tol=14, timeout=3.0)
                cur, cok = wait_cursor(exp, tol=10, timeout=2.0)
                res['evidence']['tap_after_on'] = {'expected': exp, 'event': ev, 'cursor': cur}
                ck(res, 'toggle_on_tap_works', ev is not None and cok, 'exp=%s got=%s cur=%s' % (exp, (ev or {}).get('screen_x'), cur))
                res['evidence']['toggle_on_reconnect_log'] = [l for l in c.readlog(data_dir)[before:].splitlines() if '触摸通道已连接' in l][-3:]
                h.clk(hwnd, 1249, 121, 1.0)
                res['evidence']['main_after_toggle'] = h.snap(hwnd, outdir, 'toggle_05_main.png')

            # stop -> restart -> stop (repeat start/stop cycle)
            log('  -- stop/restart cycle --')
            ok, _ = h.stop_stream(data_dir, hwnd, log=log, timeout=20)
            ck(res, tag + '_stop_ok', ok)
            time.sleep(1.2)
            res['evidence']['after_stop_shot'] = h.snap(hwnd, outdir, tag + '_after_stop.png')
            since = len(c.readlog(data_dir))
            pat2, _ = start_and_wait(data_dir, hwnd, since=since, timeout=55)
            ck(res, tag + '_restart_stream', pat2 == 'first frame rendered', str(pat2))
            if pat2 == 'first frame rendered':
                time.sleep(4.0)
                txt = c.readlog(data_dir)
                st = c.parse_host_stats(txt)
                res['evidence'][tag + '_restart_stats'] = st[-3:]
                ck(res, tag + '_restart_stats_present', len(st) > 0, str(st[-1] if st else None))
                info = phone_green_bbox(outdir, tag + '_phone_restart.png')
                res['evidence'][tag + '_restart_phone_shot'] = info
                ck(res, tag + '_restart_bbox_ok', info['bbox_ok'], 'diffs=%s' % (info['bbox_diffs'],))
                ok2, _ = h.stop_stream(data_dir, hwnd, log=log, timeout=20)
                ck(res, tag + '_second_stop_ok', ok2)
        else:
            res['evidence']['start_fail_log_tail'] = c.readlog(data_dir)[-4000:]
        graceful_quit_and_check(res, proc, hwnd, data_dir, tag)
    finally:
        cleanup_safe(safe_proc)
        if proc.poll() is None:
            for _p in c.list_stage_processes():
                c.run_cmd(['taskkill', '/F', '/PID', str(_p['pid']), '/T'], timeout=15)
            try: proc.kill()
            except Exception: pass
    res['finished_at'] = c.now_iso()
    c.write_json(os.path.join(outdir, tag + '.json'), res)
    log('  phase %s done: %d/%d checks pass' % (tag, sum(1 for v in res['checks'].values() if v), len(res['checks'])))
    return res

# ------------------------------------------------------------------ auto stream
def phase_auto():
    tag = 'auto'
    outdir = os.path.join(OUT_ROOT, tag); os.makedirs(outdir, exist_ok=True)
    res = {'phase': tag, 'started_at': c.now_iso(), 'checks': {}, 'evidence': {}}
    log('=== phase auto ===')
    prep_common()
    safe_proc, safe_ready = h.start_safe_target(log)
    res['evidence']['safe_ready'] = safe_ready
    # positive: --stream with auto_stream=true
    data_dir = os.path.join(E2E, 'staging', 'data-full-auto')
    c.prepare_data_dir(data_dir, {'mode': 'mirror', 'fps': 60, 'touch': True, 'auto_stream': True,
                                  'auto_stream_wait': 30, 'autostart': False, 'close_action': 'quit', 'check_updates': False})
    proc = c.launch_gui(data_dir, extra=['--stream'])
    hwnd = c.find_window(timeout=20, pid=proc.pid)
    ck(res, 'auto_window_appeared', bool(hwnd))
    if hwnd:
        h.activate(hwnd); time.sleep(0.6)
        res['evidence']['auto_main'] = h.snap(hwnd, outdir, 'auto_01_main.png')
        pat, _ = c.wait_log(data_dir, [r'first frame rendered', r'开机自动投屏：等了', r'开机自动投屏没有开始', r'投屏失败', r'开始失败'], timeout=60, since=0)
        txt = c.readlog(data_dir)
        res['evidence']['auto_log_tail'] = [l for l in txt.splitlines() if '自动投屏' in l or '投屏已开始' in l or 'first frame' in l or '手机到了' in l][-15:]
        ck(res, 'auto_wait_start_log', '开机自动投屏：开始等手机' in txt)
        ck(res, 'auto_phone_arrived_log', '开机自动投屏：手机到了' in txt)
        ck(res, 'auto_stream_started', pat == 'first frame rendered', str(pat))
        if pat == 'first frame rendered':
            stream_checks(res, outdir, data_dir, hwnd, 60, 'auto', wait_s=5.0)
            h.stop_stream(data_dir, hwnd, log=log, timeout=20)
        graceful_quit_and_check(res, proc, hwnd, data_dir, 'auto')
    cleanup_safe(safe_proc)
    # negative: --stream with auto_stream=false
    data_dir2 = os.path.join(E2E, 'staging', 'data-full-auto-off')
    c.prepare_data_dir(data_dir2, {'mode': 'mirror', 'fps': 60, 'touch': True, 'auto_stream': False,
                                   'autostart': False, 'close_action': 'quit', 'check_updates': False})
    proc2 = c.launch_gui(data_dir2, extra=['--stream'])
    hwnd2 = c.find_window(timeout=20, pid=proc2.pid)
    ck(res, 'auto_off_window_appeared', bool(hwnd2))
    if hwnd2:
        pat2, _ = c.wait_log(data_dir2, [r'命令行带了 --stream，但设置里', r'投屏已开始', r'first frame rendered'], timeout=15, since=0)
        txt2 = c.readlog(data_dir2)
        ck(res, 'auto_off_log_skip', '命令行带了 --stream，但设置里「开机后自动开始投屏」是关的，这次不自动开始。' in txt2)
        ck(res, 'auto_off_no_stream', '投屏已开始' not in txt2 and 'first frame rendered' not in txt2)
        res['evidence']['auto_off_log'] = [l for l in txt2.splitlines() if '自动投屏' in l or 'stream' in l.lower()][-8:]
        graceful_quit_and_check(res, proc2, hwnd2, data_dir2, 'auto_off')
    res['finished_at'] = c.now_iso()
    c.write_json(os.path.join(outdir, 'auto.json'), res)
    log('  phase auto done: %d/%d checks pass' % (sum(1 for v in res['checks'].values() if v), len(res['checks'])))
    return res

# ------------------------------------------------------------------ UI pages
def phase_ui():
    tag = 'ui'
    outdir = os.path.join(OUT_ROOT, tag); os.makedirs(outdir, exist_ok=True)
    data_dir = os.path.join(E2E, 'staging', 'data-full-ui')
    res = {'phase': tag, 'started_at': c.now_iso(), 'checks': {}, 'evidence': {}}
    log('=== phase ui ===')
    prep_common()
    c.prepare_data_dir(data_dir, {'mode': 'mirror', 'fps': 60, 'touch': True, 'autostart': False,
                                  'auto_stream': False, 'close_action': 'ask', 'check_updates': False,
                                  'notify': True, 'notify_update': True, 'notify_driver': True, 'notify_fail': True,
                                  'notify_stream': True, 'notify_apk': True, 'notify_misc': True})
    proc = c.launch_gui(data_dir)
    hwnd = c.find_window(timeout=20, pid=proc.pid)
    ck(res, 'ui_window_appeared', bool(hwnd))
    if not hwnd:
        res['finished_at'] = c.now_iso(); c.write_json(os.path.join(outdir, 'ui.json'), res); return res
    h.activate(hwnd); time.sleep(0.8)
    res['evidence']['01_main'] = h.snap(hwnd, outdir, 'ui_01_main.png')
    ck(res, 'ui_main_nonblank', res['evidence']['01_main'].get('nonblank'))
    # open settings
    h.clk(hwnd, 1288, 66, 1.2)
    res['evidence']['02_settings'] = h.snap(hwnd, outdir, 'ui_02_settings.png')
    ck(res, 'ui_settings_opened', res['evidence']['02_settings'].get('nonblank'))
    navs = [('picture', 172), ('codec', 214), ('device', 258), ('boot', 300), ('notify', 342), ('look', 384), ('manual', 427), ('about', 469)]
    for name, y in navs:
        h.clk(hwnd, 75, y, 1.0)
        info = h.snap(hwnd, outdir, 'ui_%s_%s.png' % ('03' if name == 'picture' else '04', name))
        res['evidence']['page_' + name] = info
        ck(res, 'ui_page_%s_nonblank' % name, info.get('nonblank'))
    # about page: open about modal
    h.clk(hwnd, 75, 469, 0.8)
    h.clk(hwnd, 672, 277, 1.4)
    res['evidence']['about_modal'] = h.snap(hwnd, outdir, 'ui_05_about_modal.png')
    ck(res, 'ui_about_modal_nonblank', res['evidence']['about_modal'].get('nonblank'))
    h.clk(hwnd, 10, 900, 0.8)
    res['evidence']['after_about_modal'] = h.snap(hwnd, outdir, 'ui_06_after_about_modal.png')
    # manual page: open manual modal
    h.clk(hwnd, 75, 427, 0.8)
    h.clk(hwnd, 451, 366, 1.4)
    res['evidence']['manual_modal'] = h.snap(hwnd, outdir, 'ui_07_manual_modal.png')
    ck(res, 'ui_manual_modal_nonblank', res['evidence']['manual_modal'].get('nonblank'))
    h.clk(hwnd, 10, 900, 0.8)
    # notify page: send test notification
    h.clk(hwnd, 75, 342, 0.8)
    before = len(c.readlog(data_dir))
    h.clk(hwnd, 458, 438, 1.8)
    txt = c.readlog(data_dir)[before:]
    res['evidence']['notify_log'] = [l for l in txt.splitlines() if '通知' in l][-8:]
    ck(res, 'ui_test_notify_logged', '发一条测试通知' in txt)
    ck(res, 'ui_test_notify_no_error', '通知发送失败' not in txt)
    res['evidence']['notify_page'] = h.snap(hwnd, outdir, 'ui_08_notify.png')
    # boot page snapshot
    h.clk(hwnd, 75, 300, 0.8)
    res['evidence']['boot_page'] = h.snap(hwnd, outdir, 'ui_09_boot.png')
    # finish settings
    h.clk(hwnd, 1249, 121, 1.0)
    res['evidence']['main_after_settings'] = h.snap(hwnd, outdir, 'ui_10_main_after.png')
    # close with ask: first cancel (backdrop), window must stay alive; then quit
    c.user32.PostMessageW(hwnd, 0x0010, 0, 0)
    time.sleep(1.8)
    res['evidence']['ask_dialog'] = h.snap(hwnd, outdir, 'ui_11_ask_close.png')
    ck(res, 'ui_ask_dialog_alive', proc.poll() is None and c.user32.IsWindow(hwnd))
    ck(res, 'ui_ask_dialog_nonblank', res['evidence']['ask_dialog'].get('nonblank'))
    h.clk(hwnd, 10, 900, 1.2)
    alive_after_cancel = proc.poll() is None and c.user32.IsWindow(hwnd)
    ck(res, 'ui_ask_cancel_keeps_window', alive_after_cancel)
    res['evidence']['after_cancel'] = h.snap(hwnd, outdir, 'ui_12_after_cancel.png')
    if alive_after_cancel:
        c.user32.PostMessageW(hwnd, 0x0010, 0, 0)
        time.sleep(1.8)
        res['evidence']['ask_dialog2'] = h.snap(hwnd, outdir, 'ui_13_ask_close2.png')
        h.clk(hwnd, 1322 // 2 + 182, 988 // 2 + 83, 1.0)  # 退出 button
        t0 = time.time()
        while time.time() - t0 < 12 and proc.poll() is None:
            time.sleep(0.2)
    code = proc.poll()
    ck(res, 'ui_ask_quit_exits_0', code == 0, 'code=%s' % code)
    leftovers = c.list_stage_processes()
    ck(res, 'ui_no_leftover_process', len(leftovers) == 0, str([p['pid'] for p in leftovers]))
    if code is None:
        for p in leftovers:
            c.run_cmd(['taskkill', '/F', '/PID', str(p['pid']), '/T'], timeout=15)
        try: proc.kill()
        except Exception: pass
    res['finished_at'] = c.now_iso()
    c.write_json(os.path.join(outdir, 'ui.json'), res)
    log('  phase ui done: %d/%d checks pass' % (sum(1 for v in res['checks'].values() if v), len(res['checks'])))
    return res

# ------------------------------------------------------------------ MINOR-1 autostart UI
def phase_minor1():
    tag = 'minor1'
    outdir = os.path.join(OUT_ROOT, tag); os.makedirs(outdir, exist_ok=True)
    data_dir = os.path.join(E2E, 'staging', 'data-full-minor1')
    res = {'phase': tag, 'started_at': c.now_iso(), 'checks': {}, 'evidence': {}}
    log('=== phase minor1 ===')
    prep_common()
    # clean state first
    c.run_cmd(['schtasks', '/Delete', '/TN', 'DroidExtend', '/F'], timeout=20)
    c.run_cmd(['reg', 'delete', h.RUN_KEY, '/v', 'DroidExtend', '/f'], timeout=20)
    own_cmd = '"%s" gui' % c.STAGE_EXE
    # Probe why the scheduled task path may be unavailable in this environment.
    probe_rc, probe_out, probe_err = c.run_cmd(['schtasks', '/Create', '/F', '/SC', 'ONLOGON', '/TN', 'DroidExtendProbe11', '/RL', 'HIGHEST', '/TR', 'cmd.exe /c exit'], timeout=20)
    c.run_cmd(['schtasks', '/Delete', '/TN', 'DroidExtendProbe11', '/F'], timeout=20)
    res['evidence']['scheduler_probe'] = {'rc': probe_rc, 'out': probe_out[-400:], 'err': probe_err[-400:]}
    foreign_cmd = r'"C:\Other\DroidExtend.exe" gui --minimized'
    # --- Phase B2: autostart=true at startup with a foreign entry -> keep it and say so
    data_b2 = os.path.join(E2E, 'staging', 'data-full-minor1-b2')
    c.prepare_data_dir(data_b2, {'mode': 'mirror', 'fps': 60, 'touch': True, 'autostart': True,
                                 'auto_stream': False, 'close_action': 'quit', 'check_updates': False})
    c.run_cmd(['reg', 'add', h.RUN_KEY, '/v', 'DroidExtend', '/t', 'REG_SZ', '/d', foreign_cmd, '/f'], timeout=20)
    proc_b2 = c.launch_gui(data_b2)
    hwnd_b2 = c.find_window(timeout=20, pid=proc_b2.pid)
    ck(res, 'm1b_window_appeared', bool(hwnd_b2))
    if hwnd_b2:
        h.activate(hwnd_b2); time.sleep(0.8)
        txt_b2 = c.readlog(data_b2)
        res['evidence']['b2_log'] = [l for l in txt_b2.splitlines() if '开机自动启动' in l or '其它副本' in l][-8:]
        ck(res, 'm1b_foreign_kept_log', '检测到其它副本的开机自动启动项' in txt_b2 and '已保留未改动' in txt_b2)
        ck(res, 'm1b_foreign_kept_log2', '本次未写入本副本的开机自动启动项' in txt_b2)
        ck(res, 'm1b_foreign_run_unchanged', (h.reg_droid() or {}).get('data') == foreign_cmd, str(h.reg_droid()))
        exb, _ = h.task_query()
        ck(res, 'm1b_foreign_no_task_created', not exb)
        graceful_quit_and_check(res, proc_b2, hwnd_b2, data_b2, 'm1b')
    c.run_cmd(['schtasks', '/Delete', '/TN', 'DroidExtend', '/F'], timeout=20)
    c.run_cmd(['reg', 'delete', h.RUN_KEY, '/v', 'DroidExtend', '/f'], timeout=20)
    c.prepare_data_dir(data_dir, {'mode': 'mirror', 'fps': 60, 'touch': True, 'autostart': False,
                                  'auto_stream': False, 'close_action': 'quit', 'check_updates': False})
    # --- Phase B: foreign entry preserved at startup
    c.run_cmd(['reg', 'add', h.RUN_KEY, '/v', 'DroidExtend', '/t', 'REG_SZ', '/d', foreign_cmd, '/f'], timeout=20)
    res['evidence']['run_before'] = h.reg_droid()
    proc = c.launch_gui(data_dir)
    hwnd = c.find_window(timeout=20, pid=proc.pid)
    ck(res, 'm1_window_appeared', bool(hwnd))
    if not hwnd:
        res['finished_at'] = c.now_iso(); c.write_json(os.path.join(outdir, 'minor1.json'), res); return res
    h.activate(hwnd); time.sleep(0.8)
    txt = c.readlog(data_dir)
    ck(res, 'm1_foreign_kept_log', '检测到其它副本的开机自动启动项' in txt and '已保留未改动' in txt)
    ck(res, 'm1_foreign_kept_log2_absent_when_off', '本次未写入本副本的开机自动启动项' not in txt)
    ck(res, 'm1_foreign_run_unchanged', (h.reg_droid() or {}).get('data') == foreign_cmd, str(h.reg_droid()))
    ex, _ = h.task_query()
    ck(res, 'm1_foreign_no_task_created', not ex)
    res['evidence']['run_after_startup'] = h.reg_droid()
    res['evidence']['b_log'] = [l for l in txt.splitlines() if '开机自动启动' in l or '其它副本' in l][-8:]
    # --- Phase C: explicit toggle ON in UI -> force write own task, clear foreign run
    h.clk(hwnd, 1288, 66, 1.2)
    res['evidence']['c_settings'] = h.snap(hwnd, outdir, 'm1_01_settings.png')
    h.clk(hwnd, 75, 300, 1.0)
    res['evidence']['c_boot_page'] = h.snap(hwnd, outdir, 'm1_02_boot.png')
    before = len(c.readlog(data_dir))
    h.clk(hwnd, 391, 190, 2.2)
    s1 = h.read_settings(data_dir)
    txt1 = c.readlog(data_dir)[before:]
    ex1, tq1 = h.task_query()
    run1 = h.reg_droid()
    res['evidence']['c_after_on'] = {'settings_autostart': s1.get('autostart'), 'task_exists': ex1, 'task_out': tq1['out'][-800:], 'run': run1,
                                     'log': [l for l in txt1.splitlines() if '开机自动启动' in l or '其它副本' in l][-8:]}
    ck(res, 'm1_toggle_on_settings', s1.get('autostart') is True, str(s1.get('autostart')))
    ck(res, 'm1_toggle_on_log', '已设置开机自动启动：' in txt1, str(res['evidence']['c_after_on']['log']))
    own_run = (run1 or {}).get('data') == own_cmd
    ck(res, 'm1_toggle_on_own_entry_created', bool(ex1) or own_run, 'task=%s run=%s' % (ex1, run1))
    ck(res, 'm1_toggle_on_foreign_run_cleared', run1 is None or own_run, str(run1))
    res['evidence']['c_after_on_shot'] = h.snap(hwnd, outdir, 'm1_03_boot_on.png')
    # toggle OFF -> own task removed
    before = len(c.readlog(data_dir))
    h.clk(hwnd, 391, 190, 2.2)
    s2 = h.read_settings(data_dir)
    txt2 = c.readlog(data_dir)[before:]
    ex2, _ = h.task_query()
    res['evidence']['c_after_off'] = {'settings_autostart': s2.get('autostart'), 'task_exists': ex2, 'log': [l for l in txt2.splitlines() if '开机自动启动' in l][-8:]}
    ck(res, 'm1_toggle_off_settings', s2.get('autostart') is False, str(s2.get('autostart')))
    ck(res, 'm1_toggle_off_log', '已取消开机自动启动。' in txt2, str(res['evidence']['c_after_off']['log']))
    ck(res, 'm1_toggle_off_task_removed', not ex2)
    res['evidence']['c_after_off_shot'] = h.snap(hwnd, outdir, 'm1_04_boot_off.png')
    h.clk(hwnd, 1249, 121, 1.0)
    graceful_quit_and_check(res, proc, hwnd, data_dir, 'm1')
    # cleanup any leftover autostart state
    c.run_cmd(['schtasks', '/Delete', '/TN', 'DroidExtend', '/F'], timeout=20)
    c.run_cmd(['reg', 'delete', h.RUN_KEY, '/v', 'DroidExtend', '/f'], timeout=20)
    res['evidence']['cleanup_run'] = h.reg_droid()
    ex3, _ = h.task_query()
    ck(res, 'm1_cleanup_clean', res['evidence']['cleanup_run'] is None and not ex3)
    res['finished_at'] = c.now_iso()
    c.write_json(os.path.join(outdir, 'minor1.json'), res)
    log('  phase minor1 done: %d/%d checks pass' % (sum(1 for v in res['checks'].values() if v), len(res['checks'])))
    return res

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--phase', default='all')
    ap.add_argument('--only', default='')
    a = ap.parse_args()
    os.makedirs(OUT_ROOT, exist_ok=True)
    phases = {
        'mirror60': lambda: phase_mirror(60, gestures=True, toggle=True),
        'mirror30': lambda: phase_mirror(30, gestures=False, toggle=False),
        'mirror120': lambda: phase_mirror(120, gestures=False, toggle=False),
        'auto': phase_auto,
        'ui': phase_ui,
        'minor1': phase_minor1,
    }
    names = list(phases) if a.phase == 'all' else [a.phase]
    if a.only: names = [n for n in names if n in a.only.split(',')]
    summary = {'started_at': c.now_iso(), 'exe': c.STAGE_EXE, 'exe_sha256': c.sha256_file(c.STAGE_EXE), 'results': {}}
    for n in names:
        try:
            r = phases[n]()
        except Exception as e:
            import traceback; traceback.print_exc()
            r = {'phase': n, 'error': '%s: %s' % (type(e).__name__, e), 'checks': {}, 'finished_at': c.now_iso()}
        summary['results'][n] = {'checks': r.get('checks', {}), 'error': r.get('error'),
                                 'pass': sum(1 for v in r.get('checks', {}).values() if v), 'total': len(r.get('checks', {}))}
    summary['finished_at'] = c.now_iso()
    c.write_json(os.path.join(OUT_ROOT, 'summary.json'), summary)
    log('SUMMARY: ' + json.dumps(summary['results'], ensure_ascii=False))
    return 0

if __name__ == '__main__':
    sys.exit(main())
