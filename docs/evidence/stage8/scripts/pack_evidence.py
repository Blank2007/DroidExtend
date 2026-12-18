import os, shutil, subprocess, hashlib, json, glob
s8 = r'D:\probe_test\droid-extend-s8'
src_ev = os.path.join(s8, 'tools', 'tmp', 'stage8-touch', 'evidence')
dst = os.path.join(s8, 'docs', 'evidence', 'stage8')
for sub in ('e2e', 'unit', 'build'):
    os.makedirs(os.path.join(dst, sub), exist_ok=True)
for name in sorted(os.listdir(src_ev)):
    p = os.path.join(src_ev, name)
    q = os.path.join(dst, 'e2e', name)
    if os.path.isdir(p):
        shutil.copytree(p, q, dirs_exist_ok=True)
    elif os.path.isfile(p):
        shutil.copy2(p, q)
# unit tests capture
jdk = r'C:\Users\15530\AppData\Roaming\.minecraft\runtime\java-runtime-delta\bin'
javac = os.path.join(jdk, 'javac.exe'); java = os.path.join(jdk, 'java.exe')
out = os.path.join(s8, 'tools', 'tmp', 'stage8-touch', 'jvmtest_evidence')
shutil.rmtree(out, ignore_errors=True); os.makedirs(out)
env = dict(os.environ, JAVA_HOME=os.path.dirname(jdk))
srcdir = os.path.join(s8, 'android', 'src', 'com', 'droidextend')
testdir = os.path.join(s8, 'android', 'test')
lines = []
for name, files in [('InputQueueTest', ['InputQueue.java','InputQueueTest.java']), ('TouchAuthTest', ['TouchAuth.java','TouchAuthTest.java']), ('TouchMathTest', ['TouchMath.java','TouchMathTest.java'])]:
    srcs = [os.path.join(testdir if f.endswith('Test.java') else srcdir, f) for f in files]
    r1 = subprocess.run([javac, '-encoding', 'UTF-8', '-nowarn', '-d', out] + srcs, capture_output=True, text=True, env=env)
    r2 = subprocess.run([java, '-ea', '-cp', out, 'com.droidextend.' + name], capture_output=True, text=True, env=env)
    lines.append('$ java -ea -cp jvmtest com.droidextend.%s' % name)
    lines.append((r2.stdout + r2.stderr).strip())
    lines.append('exit=%d' % r2.returncode)
    if r1.returncode != 0: lines.append('javac rc=%d %s' % (r1.returncode, r1.stderr))
open(os.path.join(dst, 'unit', 'jvm_tests.txt'), 'w', encoding='utf-8').write('\n'.join(lines) + '\n')
print('\n'.join(lines))
# build info
apk = os.path.join(s8, 'dist', 'DroidExtend.apk')
data = open(apk, 'rb').read()
info = []
info.append('apk: dist/DroidExtend.apk')
info.append('size_bytes: %d' % len(data))
info.append('sha256: %s' % hashlib.sha256(data).hexdigest())
info.append('copy: tools/tmp/stage8-touch/DroidExtend-stage8-vc72.apk sha256=%s' % hashlib.sha256(open(os.path.join(s8,'tools','tmp','stage8-touch','DroidExtend-stage8-vc72.apk'),'rb').read()).hexdigest())
aapt2 = r'D:\dsh projects\droid-extend\tools\sdk\build-tools\34.0.0\aapt2.exe'
r = subprocess.run([aapt2, 'dump', 'badging', apk], capture_output=True, text=True, env=env)
info.append('--- aapt2 dump badging ---')
info.extend([l for l in r.stdout.splitlines() if l.startswith(('package:','sdkVersion','targetSdkVersion','application-label'))][:6])
r = subprocess.run([os.path.join(jdk, '..', '..', '..', '..', 'AppData', 'Local', 'Temp', 'x')], capture_output=True) if False else None
apksigner = r'D:\dsh projects\droid-extend\tools\sdk\build-tools\34.0.0\apksigner.bat'
r = subprocess.run([apksigner, 'verify', '--verbose', '--print-certs', apk], capture_output=True, text=True, env=env)
info.append('--- apksigner verify ---')
info.extend((r.stdout + r.stderr).strip().splitlines())
open(os.path.join(dst, 'build', 'build_info.txt'), 'w', encoding='utf-8').write('\n'.join(info) + '\n')
shutil.copy2(os.path.join(s8, 'tools', 'tmp', 'stage8-touch', 'DroidExtend-stage8-vc72.apk'), os.path.join(dst, 'build', 'DroidExtend-stage8-vc72.apk'))
print('--- build info ---'); print('\n'.join(info[:24]))