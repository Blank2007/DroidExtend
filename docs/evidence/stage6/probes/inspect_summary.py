import os, subprocess, json
root = r'D:\dsh projects\droid-extend'
out = os.path.join(root, 'tools', 'tmp', 'stage6-verify', 'probes_out')
os.makedirs(out, exist_ok=True)
replay = os.path.join(root, 'tools', 'tmp', 'stage6-verify', 'probes', 'replay_stage3.bin')
open(replay, 'wb').write(bytes.fromhex('0000000109f06742001e68ce3c8065888421a00000000109f0419a1234'))
env = dict(os.environ); env['TEMP'] = env['TMP'] = os.path.join(root, 'rust', 'target', 'tmp', 'verify'); os.makedirs(env['TEMP'], exist_ok=True)
exe = os.path.join(root, 'rust', 'target', 'debug', 'dx-app.exe')
p = subprocess.run([exe, 'session', 'run', '--replay', replay, '--port', '0', '--duration', '0.6', '--json', '--no-keep-link', '--touch', 'off'], capture_output=True, env=env, timeout=30)
print('rc', p.returncode)
print('STDERR', p.stderr.decode('utf-8', 'replace')[:3000])
try:
    d = json.loads(p.stdout.decode('utf-8'))
    print('KEYS', sorted(d.keys()))
    print(json.dumps(d, ensure_ascii=False, indent=1)[:6000])
except Exception as e:
    print('parse err', e, p.stdout[:1000])