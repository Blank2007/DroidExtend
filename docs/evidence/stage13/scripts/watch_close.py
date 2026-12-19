# -*- coding: utf-8 -*-
"""Wait for the elevated DroidExtend window to be closed by the user; verify
clean shutdown, no further UAC, and VDD released (Stage 13 UAC probe part 2).
"""
import ctypes, json, os, re, subprocess, sys, time
from ctypes import wintypes
sys.path.insert(0, r'D:\probe_test\stage11-e2e')
import common11 as c

OUT = r'D:\probe_test\stage13\uac-extend'
DATA = os.path.join(OUT, 'data')
RESULT = os.path.join(OUT, 'close-result.json')
LOG = os.path.join(OUT, 'probe.log')
start_ts = time.time()
def log(msg):
    line = '[%s +%5.1fs] %s' % (time.strftime('%H:%M:%S'), time.time() - start_ts, msg)
    print(line, flush=True)
    with open(LOG, 'a', encoding='utf-8') as f: f.write(line + '\n')

k32 = ctypes.WinDLL('kernel32', use_last_error=True)
class PE(ctypes.Structure):
    _fields_ = [('dwSize', wintypes.DWORD), ('cntUsage', wintypes.DWORD), ('th32ProcessID', wintypes.DWORD),
                ('th32DefaultHeapID', ctypes.c_size_t), ('th32ModuleID', wintypes.DWORD), ('cntThreads', wintypes.DWORD),
                ('th32ParentProcessID', wintypes.DWORD), ('pcPriClassBase', wintypes.LONG), ('dwFlags', wintypes.DWORD),
                ('szExeFile', wintypes.WCHAR * 260)]
k32.CreateToolhelp32Snapshot.restype = wintypes.HANDLE
k32.CreateToolhelp32Snapshot.argtypes = [wintypes.DWORD, wintypes.DWORD]
k32.Process32FirstW.argtypes = [wintypes.HANDLE, ctypes.POINTER(PE)]
k32.Process32NextW.argtypes = [wintypes.HANDLE, ctypes.POINTER(PE)]
k32.CloseHandle.argtypes = [wintypes.HANDLE]
INVALID = ctypes.c_void_p(-1).value
def procs():
    snap = k32.CreateToolhelp32Snapshot(0x2, 0)
    if not snap or snap == INVALID: return []
    res = []
    try:
        pe = PE(); pe.dwSize = ctypes.sizeof(PE)
        if k32.Process32FirstW(snap, ctypes.byref(pe)):
            while True:
                res.append((int(pe.th32ProcessID), pe.szExeFile))
                if not k32.Process32NextW(snap, ctypes.byref(pe)): break
    finally:
        k32.CloseHandle(snap)
    return res

def env_clean():
    e = os.environ.copy(); e.pop('DROIDEXTEND_HOME', None); e.pop('DX_NO_ELEVATE', None); return e

def display_status():
    rc, out, err = c.run_cmd([c.STAGE_EXE, 'display', 'status', '--json'], timeout=40, cwd=c.STAGE_DIR, env=env_clean())
    obj = None; i = out.find('{'); j = out.rfind('}')
    if i >= 0 and j > i:
        try: obj = json.loads(out[i:j+1])
        except Exception: obj = None
    o = obj or {}; s = o.get('summary') or {}; v = o.get('vdd') or {}
    return {'monitors': s.get('monitors'), 'ours': s.get('ours'), 'state': s.get('state'),
            'vdd_enabled': v.get('enabled'), 'vdd_state': v.get('state'),
            'nodes': [{'id': n.get('id'), 'problem': n.get('problem'), 'status': n.get('status')} for n in (v.get('node') or [])]}

def readlog():
    try:
        with open(os.path.join(DATA, 'DroidExtend.log'), encoding='utf-8', errors='replace') as f: return f.read()
    except OSError: return ''

def main():
    st0 = display_status()
    log('before close: ' + json.dumps(st0, ensure_ascii=False))
    targets = [pid for pid, name in procs() if name.lower() == 'droidextend.exe']
    log('elevated DroidExtend pids before close: %s' % targets)
    if not targets:
        log('no DroidExtend running; nothing to watch')
        return 1
    consent_eps = []; active = False; last_consent = 0.0; t_close0 = time.time(); closed = False
    while time.time() - t_close0 < 240:
        now = time.time()
        pl = procs()
        cons = [pid for pid, n in pl if n.lower() == 'consent.exe']
        if cons:
            if not active or now - last_consent > 1.0:
                consent_eps.append({'first': now, 'last': now, 'pids': list(cons)}); log('consent.exe episode start %s' % cons)
            else:
                consent_eps[-1]['last'] = now
            active = True; last_consent = now
        elif active and now - last_consent > 1.0:
            active = False; log('consent.exe episode end')
        if all(pid not in [p for p, n in pl if n.lower() == 'droidextend.exe'] for pid in targets):
            closed = True; log('all DroidExtend processes exited'); break
        time.sleep(0.15)
    t_exit = time.time() - t_close0
    time.sleep(3.0)
    text = readlog()
    with open(os.path.join(OUT, 'host-run.log'), 'w', encoding='utf-8') as f: f.write(text)
    tail = [l for l in text.splitlines() if l.strip()][-10:]
    log('host log tail:\n' + '\n'.join(tail))
    st1 = display_status()
    log('after close: ' + json.dumps(st1, ensure_ascii=False))
    checks = []
    def chk(name, ok, detail=''):
        checks.append({'name': name, 'ok': bool(ok), 'detail': str(detail)[:500]})
        log('%s %s %s' % ('PASS' if ok else 'FAIL', name, detail))
    chk('window_closed_by_user', closed, 'exit after %.1fs' % t_exit)
    chk('no_uac_on_close', len(consent_eps) == 0, 'consent episodes=%d' % len(consent_eps))
    chk('log_clean_shutdown', ('收尾完成，退出。' in text) or ('会话已停止' in text), 'tail: ' + ' | '.join(tail[-4:]))
    chk('vdd_released_after_quit', st1['monitors'] == 1 and (st1['ours'] or 0) == 0 and st1['vdd_enabled'] is not True,
        'monitors=%s ours=%s vdd_enabled=%s state=%s nodes=%s' % (st1['monitors'], st1['ours'], st1['vdd_enabled'], st1['state'], st1['nodes']))
    # check descendants gone
    leftover = [n for pid, n in procs() if n.lower() in ('droidcapture.exe', 'ffmpeg.exe', 'consent.exe')]
    chk('no_leftover_capture_or_consent', len(leftover) == 0, str(leftover))
    res = {'ok': all(x['ok'] for x in checks), 'passed': sum(1 for x in checks if x['ok']), 'total': len(checks), 'checks': checks,
           'before': st0, 'after': st1, 'closed': closed, 'exit_elapsed_s': round(t_exit, 2),
           'consent_episodes': consent_eps, 'tail': tail}
    with open(RESULT, 'w', encoding='utf-8') as f: json.dump(res, f, ensure_ascii=False, indent=2)
    log('==== CLOSE RESULT %d/%d ok=%s ====' % (res['passed'], res['total'], res['ok']))
    return 0 if res['ok'] else 1

if __name__ == '__main__':
    sys.exit(main())
