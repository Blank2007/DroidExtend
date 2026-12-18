import argparse, json, os, subprocess, sys, threading, time
HOST = r'D:\dsh projects\droid-extend\host'
sys.path.insert(0, HOST)
from touch import TouchServer
class Recorder:
    def __init__(self): self.events = []; self.t0 = time.time()
    def _add(self, kind, *a): self.events.append({'t': round(time.time()-self.t0, 3), 'kind': kind, 'args': a})
    def down(self, x, y): self._add('down', x, y)
    def move(self, x, y): self._add('move', x, y)
    def up(self, x, y): self._add('up', x, y)
    def right_click(self, x, y): self._add('right_click', x, y)
    def scroll(self, dx, dy): self._add('scroll', dx, dy)
    def held_for(self): return 0
    def release(self, why=''):
        if any(e['kind'] in ('down','move') for e in self.events[-1:]) or (self.events and self.events[-1]['kind'] == 'down'): self._add('release', why)
        return False
    def set_rect(self, r): pass
    def set_device(self, d): pass
def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--serial', required=True); ap.add_argument('--adb', required=True)
    ap.add_argument('--secret', required=True); ap.add_argument('--out', required=True)
    ap.add_argument('--tap', nargs=2, type=int, default=[1068, 1600])
    a = ap.parse_args()
    env = dict(os.environ); env['TEMP'] = env.get('TEMP', r'C:\Users\15530\AppData\Local\Temp\stage8-touch')
    def adb(*args, timeout=20):
        r = subprocess.run([a.adb, '-s', a.serial, *args], capture_output=True, text=True, encoding='utf-8', errors='replace', timeout=timeout, env=env)
        return r.returncode, (r.stdout or '') + (r.stderr or '')
    logs = []
    rec = Recorder()
    srv = TouchServer(port=27184, log=lambda m: logs.append(m), injector=rec)
    srv.start()
    adb('logcat', '-c')
    adb('shell', 'am', 'force-stop', 'com.droidextend'); time.sleep(0.6)
    adb('reverse', 'tcp:27184', 'tcp:27184')
    rec.t0 = time.time()
    t_launch = time.time()
    adb('shell', 'am', 'start', '-n', 'com.droidextend/.MainActivity', '--es', 'touch_secret', a.secret)
    time.sleep(4.0)  # old host sends nothing: app must time out (2 s) and go legacy
    t_tap = time.time(); adb('shell', 'input', 'tap', str(a.tap[0]), str(a.tap[1]))
    time.sleep(0.8)
    adb('shell', 'input', 'swipe', str(a.tap[0]-150), str(a.tap[1]), str(a.tap[0]+150), str(a.tap[1]+100), '500')
    time.sleep(1.5)
    rc, cat = adb('logcat', '-d', '-s', 'DroidExtend')
    srv.stop()
    lines = [l for l in cat.splitlines() if ('input ' in l or 'DroidExtend' in l)]
    out = {'launch_wall': t_launch, 'tap_wall': t_tap, 'events': rec.events, 'stats': srv.stats, 'server_log': logs, 'logcat': cat, 'segments': [l for l in lines if any(k in l for k in ('input host', 'input auth', 'input channel', 'input write', '启动 v3'))]}
    ok = any('input host sent no challenge, continuing as legacy client' in l for l in lines) and any(e['kind']=='down' for e in rec.events) and any(e['kind']=='up' for e in rec.events)
    out['ok'] = ok
    with open(a.out, 'w', encoding='utf-8') as f: json.dump(out, f, ensure_ascii=False, indent=2)
    print(json.dumps({'ok': ok, 'event_kinds': [e['kind'] for e in rec.events], 'stats': srv.stats, 'legacy_lines': sum('input host sent no challenge' in l for l in lines), 'segments': out['segments']}, ensure_ascii=False))
if __name__ == '__main__': main()