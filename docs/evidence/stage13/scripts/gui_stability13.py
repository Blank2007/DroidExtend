# -*- coding: utf-8 -*-
"""Stage 13 no-phone 40-minute GUI stability for the 3.1.0 final exe (real window + WebView2, periodic sampling and light UI interactions)."""
import argparse, ctypes, json, os, statistics, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common11 import *
from PIL import Image, ImageStat

def responding(hwnd, timeout_ms=2000):
    if not hwnd or not user32.IsWindow(hwnd):
        return False
    out = ctypes.c_size_t(0)
    r = SendMessageTimeoutW(hwnd, 0, 0, 0, 0x0002, timeout_ms, ctypes.byref(out))
    return bool(r)

def proc_metrics(pid):
    ps = ("$p=Get-Process -Id %d -ErrorAction SilentlyContinue; if($p){ "
          "[pscustomobject]@{cpu=[math]::Round($p.CPU,3);rss=[math]::Round($p.WorkingSet64/1MB,2);"
          "private=[math]::Round($p.PrivateMemorySize64/1MB,2);threads=$p.Threads.Count;handles=$p.HandleCount;"
          "responding=$p.Responding} | ConvertTo-Json -Compress }") % int(pid)
    rc, out, err = run_cmd(['powershell', '-NoProfile', '-Command', ps], timeout=15)
    if rc == 0 and out.strip():
        try:
            d = json.loads(out.strip().splitlines()[-1])
            return d
        except Exception:
            pass
    g = get_proc_stats(pid)
    return {'cpu': g.get('cpu_seconds'), 'rss': g.get('rss_mb'), 'private': None, 'threads': None, 'handles': None, 'responding': None, 'fallback': True, 'error': g.get('error')}

def screenshot_check(hwnd, path):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    shot(hwnd, path)
    info = {'file': os.path.basename(path), 'bytes': os.path.getsize(path) if os.path.isfile(path) else 0}
    try:
        im = Image.open(path).convert('L')
        st = ImageStat.Stat(im)
        info.update({'width': im.width, 'height': im.height, 'stddev': round(st.stddev[0], 2), 'mean': round(st.mean[0], 2)})
        info['nonblank'] = bool(im.width >= 1000 and im.height >= 700 and st.stddev[0] > 3.0)
    except Exception as e:
        info['error'] = str(e); info['nonblank'] = False
    return info

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--duration', type=int, default=2400)
    ap.add_argument('--interval', type=int, default=30)
    ap.add_argument('--out', default=os.path.join(EVIDENCE_DIR, 'stability'))
    ap.add_argument('--data-dir', default=os.path.join(E2E_DIR, 'staging', 'data-stability'))
    ap.add_argument('--stage-exe', default=STAGE_EXE)
    args = ap.parse_args()
    OUT = args.out; os.makedirs(OUT, exist_ok=True); SCR = os.path.join(OUT, 'screens'); os.makedirs(SCR, exist_ok=True)
    lines = []
    def log(m):
        s = '%s %s' % (time.strftime('%H:%M:%S'), m)
        print(s, flush=True); lines.append(s)
    started_iso = now_iso(); t_start = time.time()
    res = {'started_at': started_iso, 'planned_duration_s': args.duration, 'interval_s': args.interval, 'out': OUT,
           'data_dir': args.data_dir, 'stage_exe': args.stage_exe,
           'scope': 'no-phone 40-minute GUI/WebView2 stability for the 3.1.0 final exe; real-device multi-round regression is recorded separately under evidence/real-full',
           'events': [], 'interactions': [], 'samples': [], 'screenshots': [], 'checks': [], 'errors': []}
    def check(name, ok, detail=''):
        res['checks'].append({'name': name, 'ok': bool(ok), 'detail': str(detail)[:1500]})
        log('CHECK %-32s %s %s' % (name, 'PASS' if ok else 'FAIL', str(detail)[:240]))
    proc = None; hwnd = 0
    prev_cpu = None; prev_t = None
    csv_rows = []
    try:
        kill_stage_processes(log=log)
        time.sleep(0.5)
        if not os.path.isfile(args.stage_exe):
            raise RuntimeError('staged exe missing: %s' % args.stage_exe)
        res['stage_exe_sha256'] = sha256_file(args.stage_exe); res['stage_exe_size'] = os.path.getsize(args.stage_exe)
        prepare_data_dir(args.data_dir)
        res['started_local'] = started_iso
        t0 = time.time(); proc = launch_gui(args.data_dir, extra=None, implicit=True)
        hwnd = find_window(timeout=25, pid=proc.pid)
        res['launch'] = {'pid': proc.pid, 'hwnd': hwnd, 'launch_to_window_s': round(time.time() - t0, 2), 'cmdline': 'DroidExtend.exe --data-dir ' + args.data_dir}
        log('launched pid=%s hwnd=%s window_s=%.2f' % (proc.pid, hwnd, res['launch']['launch_to_window_s']))
        check('window_appeared', bool(hwnd), res['launch'])
        if not hwnd: raise RuntimeError('GUI window did not appear')
        time.sleep(4.0); top(hwnd)
        res['window_rect_initial'] = list(rect(hwnd))
        startup_log = readlog(args.data_dir)
        for pat in ['DroidExtend v3.1.0 启动']:
            check('startup_log_' + pat.replace(' ', '_'), pat in startup_log, [l for l in startup_log.splitlines() if pat.split(' ')[0] in l][:2])
        s0 = screenshot_check(hwnd, os.path.join(SCR, 't000_start.png')); res['screenshots'].append(s0)
        check('start_screenshot_nonblank', s0.get('nonblank'), s0)

        next_interaction = 300.0
        interaction_i = 0
        cycles = ['settings_open_close', 'move_window', 'minimize_restore', 'about_open_close']
        sample_i = 0
        duration = float(args.duration)
        interval = float(args.interval)
        while True:
            now = time.time(); elapsed = now - t0
            if sample_i > 0 and elapsed >= duration:
                break
            event = ''
            if elapsed >= duration:
                event = 'end'
            interaction_ok = None
            if elapsed >= next_interaction and elapsed < duration - 5:
                mode = cycles[interaction_i % len(cycles)]
                ii = interaction_i + 1
                log('interaction #%d mode=%s at elapsed=%.1fs' % (ii, mode, elapsed))
                top(hwnd)
                ires = {'index': ii, 'mode': mode, 'at_elapsed_s': round(elapsed, 1), 'at_local': now_iso(), 'ok': False}
                try:
                    if mode == 'settings_open_close':
                        click(hwnd, 1288, 66); time.sleep(0.9)
                        si = screenshot_check(hwnd, os.path.join(SCR, 'i%02d_settings_open.png' % ii)); ires['screenshot'] = si; res['screenshots'].append(si)
                        click(hwnd, 1288, 66); time.sleep(0.8)
                        ires['ok'] = bool(si.get('nonblank')) and responding(hwnd)
                    elif mode == 'move_window':
                        l, t, r, b = rect(hwnd); w = r - l; hh = b - t
                        user32.SetWindowPos(hwnd, 0, l + 28, t + 16, 0, 0, 0x0001 | 0x0004 | 0x0010); time.sleep(0.5)
                        l2, t2, r2, b2 = rect(hwnd)
                        user32.SetWindowPos(hwnd, 0, l, t, 0, 0, 0x0001 | 0x0004 | 0x0010); time.sleep(0.5)
                        l3, t3, r3, b3 = rect(hwnd)
                        ires.update({'rect_before': [l, t, r, b], 'rect_moved': [l2, t2, r2, b2], 'rect_restored': [l3, t3, r3, b3]})
                        ires['ok'] = (l2 != l or t2 != t) and (l3 == l and t3 == t) and responding(hwnd)
                    elif mode == 'minimize_restore':
                        user32.ShowWindow(hwnd, 6); time.sleep(1.2)
                        iconic = bool(user32.IsIconic(hwnd))
                        ires['iconic_after_minimize'] = iconic
                        top(hwnd); time.sleep(0.9)
                        restored = not bool(user32.IsIconic(hwnd))
                        ires['restored_after_top'] = restored
                        si = screenshot_check(hwnd, os.path.join(SCR, 'i%02d_restored.png' % ii)); ires['screenshot'] = si; res['screenshots'].append(si)
                        ires['ok'] = iconic and restored and responding(hwnd) and bool(si.get('nonblank'))
                    elif mode == 'about_open_close':
                        click(hwnd, 1288, 66); time.sleep(0.8)
                        click(hwnd, 72, 470); time.sleep(0.9)
                        si = screenshot_check(hwnd, os.path.join(SCR, 'i%02d_about_settings.png' % ii)); ires['screenshot'] = si; res['screenshots'].append(si)
                        click(hwnd, 1288, 66); time.sleep(0.8)
                        si2 = screenshot_check(hwnd, os.path.join(SCR, 'i%02d_main_after.png' % ii)); ires['screenshot2'] = si2; res['screenshots'].append(si2)
                        ires['ok'] = bool(si.get('nonblank')) and bool(si2.get('nonblank')) and responding(hwnd)
                except Exception as e:
                    ires['error'] = str(e); ires['ok'] = False
                interaction_ok = ires['ok']
                res['interactions'].append(ires); res['events'].append({'t': round(elapsed, 1), 'event': mode, 'ok': ires['ok']})
                log('interaction #%d ok=%s' % (ii, ires['ok']))
                interaction_i += 1
                next_interaction += 300.0
                event = mode
            m = proc_metrics(proc.pid) if proc.poll() is None else None
            alive_proc = proc.poll() is None
            win_alive = bool(hwnd and user32.IsWindow(hwnd))
            win_visible = bool(win_alive and user32.IsWindowVisible(hwnd))
            win_iconic = bool(win_alive and user32.IsIconic(hwnd))
            tmsg0 = time.time(); resp = responding(hwnd, 2000) if win_alive else False; resp_ms = round((time.time() - tmsg0) * 1000.0, 1)
            ltxt = readlog(args.data_dir)
            err_lines = [l for l in ltxt.splitlines() if '[ERR]' in l]
            rss = m.get('rss') if m else None; cpu = m.get('cpu') if m else None
            cpu_pct = None
            if m and cpu is not None and prev_cpu is not None and prev_t is not None and now > prev_t:
                cpu_pct = round((float(cpu) - float(prev_cpu)) / (now - prev_t) * 100.0, 2)
            if m and cpu is not None:
                prev_cpu = float(cpu); prev_t = now
            row = {'sample_index': sample_i, 'ts_local': now_iso(), 'elapsed_s': round(elapsed, 1),
                   'pid': proc.pid, 'alive': alive_proc, 'rss_mb': rss, 'private_mb': m.get('private') if m else None,
                   'cpu_seconds': cpu, 'cpu_pct_delta': cpu_pct,
                   'threads': m.get('threads') if m else None, 'handles': m.get('handles') if m else None,
                   'proc_responding': (m.get('responding') if m else None),
                   'window_alive': win_alive, 'window_visible': win_visible, 'window_iconic': win_iconic,
                   'msg_responding': resp, 'msg_resp_ms': resp_ms,
                   'log_bytes': len(ltxt.encode('utf-8', 'replace')), 'log_lines': len(ltxt.splitlines()), 'log_err_lines': len(err_lines),
                   'interaction_ok': interaction_ok, 'event': event}
            res['samples'].append(row); csv_rows.append(row)
            status = {'updated_at': now_iso(), 'started_at': started_iso, 'elapsed_s': round(elapsed, 1), 'planned_duration_s': args.duration,
                      'samples': sample_i + 1, 'last_rss_mb': rss, 'last_cpu_pct': cpu_pct, 'alive': alive_proc,
                      'window_alive': win_alive, 'last_interaction': (res['interactions'][-1] if res['interactions'] else None)}
            write_json(os.path.join(OUT, 'stability-status.json'), status)
            if sample_i % 10 == 0 or event:
                log('sample %d elapsed=%.0fs rss=%sMB cpu=%s%% threads=%s handles=%s resp=%s alive=%s/%s' % (sample_i, elapsed, rss, cpu_pct, row['threads'], row['handles'], resp, alive_proc, win_alive))
            if not alive_proc:
                res['errors'].append('process exited at elapsed=%.1fs code=%s' % (elapsed, proc.poll()))
                break
            sample_i += 1
            nxt = t0 + sample_i * interval
            while True:
                rem = nxt - time.time()
                if rem <= 0.05: break
                time.sleep(min(rem, 2.0))
        if proc.poll() is None and hwnd and user32.IsWindow(hwnd):
            top(hwnd); time.sleep(0.4)
            sf = screenshot_check(hwnd, os.path.join(SCR, 't_end.png')); res['screenshots'].append(sf)
        before = len(readlog(args.data_dir))
        if proc.poll() is None:
            q = graceful_quit(proc, hwnd, args.data_dir, log=log, timeout=18)
        else:
            q = {'exit_code': proc.poll(), 'forced_kill': False, 'already_exited': True}
        res['quit'] = q
        qlog = readlog(args.data_dir)[before:]
        res['quit_log_tail'] = qlog[-1500:]
        time.sleep(0.8)
        res['leftover_processes'] = list_stage_processes()
        final_log = readlog(args.data_dir)
        archive_text(os.path.join(OUT, 'DroidExtend.log'), final_log)
        res['final_log_lines'] = len(final_log.splitlines())
        res['log_error_lines'] = [l for l in final_log.splitlines() if '[ERR]' in l]
    except Exception as e:
        res['errors'].append('%s: %s' % (type(e).__name__, e)); log('ERROR ' + res['errors'][-1])
        try:
            if proc and proc.poll() is None: graceful_quit(proc, hwnd or 0, args.data_dir, log=log, timeout=8)
        except Exception:
            pass
    finally:
        ended = time.time(); duration_actual = round(ended - t_start, 1)
        res['finished_at'] = now_iso(); res['actual_duration_s'] = duration_actual
        res['samples_total'] = len(res['samples'])
        rss_vals = [s['rss_mb'] for s in res['samples'] if isinstance(s.get('rss_mb'), (int, float))]
        cpu_vals = [s['cpu_seconds'] for s in res['samples'] if isinstance(s.get('cpu_seconds'), (int, float))]
        thread_vals = [s['threads'] for s in res['samples'] if isinstance(s.get('threads'), (int, float))]
        handle_vals = [s['handles'] for s in res['samples'] if isinstance(s.get('handles'), (int, float))]
        alive_samples = [s for s in res['samples'] if s.get('window_alive')]
        resp_samples = [s for s in res['samples'] if s.get('msg_responding')]
        summary = {'samples': len(res['samples']), 'duration_s': duration_actual,
                   'window_alive_samples': len(alive_samples), 'window_alive_rate': round(len(alive_samples) / max(1, len(res['samples'])), 4),
                   'responsive_samples': len(resp_samples), 'responsive_rate': round(len(resp_samples) / max(1, len(res['samples'])), 4),
                   'unresponsive_count': sum(1 for s in res['samples'] if s.get('window_alive') and not s.get('msg_responding')),
                   'crash_count': 1 if res.get('errors') else 0,
                   'rss_first_mb': rss_vals[0] if rss_vals else None, 'rss_last_mb': rss_vals[-1] if rss_vals else None,
                   'rss_peak_mb': max(rss_vals) if rss_vals else None, 'rss_min_mb': min(rss_vals) if rss_vals else None,
                   'rss_delta_mb': round(rss_vals[-1] - rss_vals[0], 2) if len(rss_vals) >= 2 else None,
                   'rss_mean_mb': round(statistics.mean(rss_vals), 2) if rss_vals else None,
                   'cpu_total_seconds': (round(cpu_vals[-1] - cpu_vals[0], 2) if len(cpu_vals) >= 2 else None),
                   'cpu_avg_pct': round(statistics.mean([s['cpu_pct_delta'] for s in res['samples'] if isinstance(s.get('cpu_pct_delta'), (int, float))]), 2) if any(isinstance(s.get('cpu_pct_delta'), (int, float)) for s in res['samples']) else None,
                   'threads_first': thread_vals[0] if thread_vals else None, 'threads_last': thread_vals[-1] if thread_vals else None, 'threads_peak': max(thread_vals) if thread_vals else None,
                   'handles_first': handle_vals[0] if handle_vals else None, 'handles_last': handle_vals[-1] if handle_vals else None, 'handles_peak': max(handle_vals) if handle_vals else None,
                   'interactions_total': len(res['interactions']), 'interactions_ok': sum(1 for i in res['interactions'] if i.get('ok')),
                   'screenshots_total': len(res['screenshots']), 'screenshots_nonblank': sum(1 for s in res['screenshots'] if s.get('nonblank')),
                   'quit': res.get('quit'), 'leftover_processes': len(res.get('leftover_processes') or [])}
        res['summary'] = summary
        check('duration_at_least_planned', duration_actual >= args.duration - 5, duration_actual)
        check('samples_at_least_80', len(res['samples']) >= 80, len(res['samples']))
        check('no_crash', not any('process exited' in e or 'ERROR' in e for e in res['errors']) and summary['crash_count'] == 0, res['errors'])
        check('window_alive_rate_full', summary['window_alive_rate'] == 1.0, summary['window_alive_rate'])
        check('unresponsive_count_zero', summary['unresponsive_count'] == 0, summary['unresponsive_count'])
        check('interactions_all_ok', summary['interactions_total'] >= 7 and summary['interactions_ok'] == summary['interactions_total'], '%d/%d' % (summary['interactions_ok'], summary['interactions_total']))
        check('screenshots_nonblank', summary['screenshots_total'] > 0 and summary['screenshots_nonblank'] == summary['screenshots_total'], '%d/%d' % (summary['screenshots_nonblank'], summary['screenshots_total']))
        check('quit_exit_code0', (res.get('quit') or {}).get('exit_code') == 0 and not (res.get('quit') or {}).get('forced_kill'), res.get('quit'))
        check('no_leftover_process', summary['leftover_processes'] == 0, res.get('leftover_processes'))
        check('no_runtime_err_log_lines', len(res.get('log_error_lines') or []) == 0, (res.get('log_error_lines') or [])[:3])
        check('rss_below_512mb', bool(rss_vals) and max(rss_vals) < 512, summary['rss_peak_mb'])
        check('rss_growth_bounded', (summary['rss_delta_mb'] is not None) and abs(summary['rss_delta_mb']) < 150, summary['rss_delta_mb'])
        res['pass'] = all(c['ok'] for c in res['checks']) and not res['errors']
        import csv
        cols = ['sample_index','ts_local','elapsed_s','pid','alive','rss_mb','private_mb','cpu_seconds','cpu_pct_delta','threads','handles','proc_responding','window_alive','window_visible','window_iconic','msg_responding','msg_resp_ms','log_bytes','log_lines','log_err_lines','interaction_ok','event']
        with open(os.path.join(OUT, 'stability.csv'), 'w', encoding='utf-8-sig', newline='') as f:
            w = csv.DictWriter(f, fieldnames=cols, extrasaction='ignore'); w.writeheader()
            for row in csv_rows: w.writerow(row)
        with open(os.path.join(OUT, 'stability-samples.jsonl'), 'w', encoding='utf-8') as f:
            for row in res['samples']: f.write(json.dumps(row, ensure_ascii=False) + '\n')
        write_json(os.path.join(OUT, 'stability.json'), res)
        archive_text(os.path.join(OUT, 'run.log'), '\n'.join(lines) + '\n')
        md = ['# Stage 13 no-phone GUI stability (3.1.0, 40 min)', '',
              '- Started: %s' % started_iso, '- Finished: %s' % res['finished_at'], '- Actual duration: %s s (planned %s s)' % (duration_actual, args.duration),
              '- Exe: %s (sha256 %s, %d B)' % (args.stage_exe, res.get('stage_exe_sha256'), res.get('stage_exe_size', 0)),
              '- Data dir: %s' % args.data_dir, '- Scope: %s' % res['scope'],
              '- Result: **%s**' % ('PASS' if res['pass'] else 'FAIL'), '',
              '## Summary', '', '~~~json', json.dumps(summary, ensure_ascii=False, indent=2), '~~~', '',
              '## Checks', '']
        for c in res['checks']:
            md.append('- [%s] %s — %s' % ('x' if c['ok'] else ' ', c['name'], c['detail'].replace('\n', ' ')[:300]))
        md += ['', '## Interactions', '']
        for it in res['interactions']:
            md.append('- #%d %s at %ss: ok=%s %s' % (it['index'], it['mode'], it['at_elapsed_s'], it['ok'], it.get('error', '')))
        md += ['', '## Screenshots', '']
        for s in res['screenshots']:
            md.append('- %s: %sx%s, stddev=%s, nonblank=%s' % (s.get('file'), s.get('width'), s.get('height'), s.get('stddev'), s.get('nonblank')))
        md += ['', '## Related real-device evidence', '',
               '- Full multi-round real-device regression (mirror 60/30/120 fps, gestures, touch toggle, auto-cast, UI pages, MINOR-1 autostart): see evidence/real-full/ and the acceptance report.',
               '- This 40-minute run covers the final 3.1.0 GUI/WebView2 process with no phone attached (idle, settings/about pages, move/minimize/restore, graceful quit).']
        if res['errors']: md += ['', '## Errors', ''] + ['- ' + e for e in res['errors']]
        archive_text(os.path.join(OUT, 'STABILITY.md'), '\n'.join(md) + '\n')
        log('STABILITY PASS=%s duration=%.1fs samples=%d rss_first=%s rss_last=%s rss_peak=%s alive_rate=%s resp_rate=%s interactions=%d/%d' % (
            res['pass'], duration_actual, len(res['samples']), summary['rss_first_mb'], summary['rss_last_mb'], summary['rss_peak_mb'], summary['window_alive_rate'], summary['responsive_rate'], summary['interactions_ok'], summary['interactions_total']))
        write_json(os.path.join(OUT, 'stability-status.json'), {'state': 'completed', 'pass': res['pass'], 'finished_at': res['finished_at'], 'summary': summary})
    return 0 if res.get('pass') else 1

if __name__ == '__main__':
    sys.exit(main())

