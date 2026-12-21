# -*- coding: utf-8 -*-
"""Stage 17: A/B test touch-off stall vs adb reverse tcp:27184."""
import os, sys, re, json, time, subprocess, datetime
sys.path.insert(0, r'D:\probe_test\stage11-e2e')
import common11 as c, harness11 as h
OUT = r'D:\probe_test\stage17\touch-ab'
DATA = os.path.join(OUT, 'data')
os.makedirs(OUT, exist_ok=True)
LOG = os.path.join(DATA, 'DroidExtend.log')
LOGCAT_FILE = os.path.join(OUT, 'logcat.txt')
RESULT = {}
def note(msg):
    print(msg, flush=True)
    with open(os.path.join(OUT, 'probe.log'), 'a', encoding='utf-8') as f:
        f.write(msg + '\n')
def reverse_list():
    rc, out, err = c.adb(['reverse', '--list'], timeout=15)
    return [l.strip() for l in out.splitlines() if l.strip()]
def has_27184():
    return any('tcp:27184' in l for l in reverse_list())
def remove_27184():
    c.adb(['reverse', '--remove', 'tcp:27184'], timeout=15)
def add_27184():
    c.adb(['reverse', 'tcp:27184', 'tcp:27184'], timeout=15)
def tap():
    c.adb(['shell', 'input', 'tap', '1068', '1600'], timeout=10)
def read_log():
    try:
        with open(LOG, encoding='utf-8', errors='replace') as f: return f.read()
    except OSError:
        return ''
def main():
    open(os.path.join(OUT, 'probe.log'), 'w', encoding='utf-8').close()
    note('exe sha=%s' % c.sha256_file(c.STAGE_EXE))
    if c.list_stage_processes():
        c.kill_stage_processes(note)
    if not h.ensure_adb(note): note('adb not ready'); return
    unlocked, _ = c.unlock_device(note)
    note('unlocked=%s' % unlocked)
    c.adb(['reverse', '--remove-all'], timeout=15)
    c.prepare_data_dir(DATA, {
        'mode': 'mirror', 'fps': 120, 'backend': 'native', 'encoder': 'h264_nvenc',
        'bitrate_mbps': 50, 'rate_control': 'cbr', 'quality': 20, 'preset': 'p1',
        'draw_mouse': True, 'log_verbose': True, 'close_action': 'quit',
        'check_updates': False, 'notify': False, 'auto_stream': False,
        'match_phone': False, 'touch': False, 'tray_on_close': True,
        'privacy_accepted': '1', 'language': 'zh',
    })
    # logcat capture
    lc = open(LOGCAT_FILE, 'wb')
    lcp = subprocess.Popen([c.ADB, '-s', c.SERIAL, 'logcat', '-c'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    lcp.wait(timeout=15)
    lcproc = subprocess.Popen([c.ADB, '-s', c.SERIAL, 'logcat', '-v', 'time', '-s', 'DroidExtend:I'], stdout=lc, stderr=subprocess.STDOUT)
    time.sleep(1.0)
    t0 = time.time()
    proc = c.launch_gui(DATA)
    hwnd = h.find_pid_window(proc.pid, timeout=30)
    note('hwnd=%s pid=%s' % (hwnd, proc.pid))
    if not hwnd: proc.kill(); lcproc.kill(); return
    pat, text = h.start_stream_and_wait(DATA, hwnd, log=note, timeout=50)
    note('start pattern=%r' % (pat,))
    # wait for stable fps and reverse
    t = time.time()
    while time.time() - t < 30:
        txt = read_log()
        if 'first frame rendered' in txt and '采集 1' in txt and re.search(r'采集\s+\d+\s+fps', txt):
            break
        time.sleep(0.5)
    time.sleep(3.0)
    note('reverse at start: %s' % reverse_list())
    phases = [
        ('A_no_tap_with_reverse', 40, False, 'keep'),
        ('B_tap_with_reverse', 40, True, 'keep'),
        ('C_tap_no_reverse', 40, True, 'remove'),
        ('D_no_tap_no_reverse', 30, False, 'remove'),
        ('E_tap_with_reverse_again', 30, True, 'add'),
    ]
    phase_results = []
    for name, dur, do_tap, rev in phases:
        if rev == 'remove' and has_27184():
            remove_27184(); time.sleep(0.5)
        elif rev == 'add' and not has_27184():
            add_27184(); time.sleep(0.5)
        before = read_log()
        off = len(before)
        t_start = time.time()
        taps = 0
        next_tap = t_start + 1.0
        while time.time() - t_start < dur:
            if do_tap and time.time() >= next_tap:
                tap(); taps += 1; next_tap += 2.0
            time.sleep(0.1)
        seg = read_log()[off:]
        behind = [l.strip() for l in seg.splitlines() if 'behind' in l]
        stats = [l.strip() for l in seg.splitlines() if '采集 ' in l and ' fps ' in l and '·' in l]
        key = [l.strip() for l in seg.splitlines() if ('关键帧' in l or 'behind' in l or '断开' in l or '重连' in l)]
        pr = {'phase': name, 'dur': dur, 'tap': do_tap, 'taps': taps, 'reverse_27184': has_27184(),
              'reverse_list': reverse_list(), 'behind_count': len(behind), 'behind_lines': behind[:12],
              'stats_lines': stats[-6:], 'key_lines': key[:16]}
        phase_results.append(pr)
        note('PHASE %s taps=%d behind=%d rev=%s' % (name, taps, len(behind), pr['reverse_27184']))
        for l in behind[:6]: note('   ' + l)
        for l in stats[-2:]: note('   ' + l)
        RESULT.setdefault('phases', []).append(pr)
    # stop stream and quit
    ok, _ = c.stop_stream_click(hwnd, DATA)
    gq = c.graceful_quit(proc, hwnd, DATA)
    note('stop=%s quit=%s' % (ok, gq))
    lcproc.terminate()
    try: lcproc.wait(timeout=5)
    except Exception: lcproc.kill()
    lc.close()
    c.adb(['reverse', '--remove-all'], timeout=15)
    # logcat summary
    with open(LOGCAT_FILE, encoding='utf-8', errors='replace') as f:
        lctext = f.read()
    RESULT['logcat_lines'] = [l for l in lctext.splitlines() if l.strip()][-400:]
    RESULT['exe_sha256'] = c.sha256_file(c.STAGE_EXE)
    RESULT['start_pattern'] = pat
    with open(os.path.join(OUT, 'result.json'), 'w', encoding='utf-8') as f:
        json.dump(RESULT, f, ensure_ascii=False, indent=2)
    note('DONE')
if __name__ == '__main__': main()
