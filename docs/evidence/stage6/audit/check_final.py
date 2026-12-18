import hashlib, json, os, re, subprocess, sys, time
ROOT = r'D:\dsh projects\droid-extend'
def sha(p):
    h = hashlib.sha256()
    with open(p,'rb') as f:
        for b in iter(lambda: f.read(1<<20), b''): h.update(b)
    return h.hexdigest()
out = []
def P(*a):
    out.append(' '.join(str(x) for x in a)); print(*a)
exe = os.path.join(ROOT, r'rust\target\debug\dx-app.exe')
st = os.stat(exe)
P('EXE', exe, 'size', st.st_size, 'mtime', time.strftime('%Y-%m-%d %H:%M:%S', time.localtime(st.st_mtime)), 'sha256', sha(exe))
v = subprocess.run([exe,'--version'], capture_output=True, text=True)
P('VERSION rc', v.returncode, repr(v.stdout.strip()), repr(v.stderr.strip()))
vj = subprocess.run([exe,'--version','--json'], capture_output=True, text=True)
P('VERSION_JSON rc', vj.returncode, vj.stdout.strip().replace('\n',' '))
files = [
 r'rust\dx-input\src\auth.rs', r'rust\dx-input\src\injector.rs', r'rust\dx-input\src\lib.rs', r'rust\dx-input\src\server.rs', r'rust\dx-input\src\types.rs', r'rust\dx-input\src\win32.rs', r'rust\dx-input\tests\loopback.rs',
 r'rust\dx-input\Cargo.toml', r'rust\dx-session\src\session.rs', r'rust\dx-app\src\cli\input.rs', r'rust\dx-app\src\cli\session.rs', r'rust\dx-app\src\cli.rs', r'rust\dx-app\Cargo.toml', r'rust\Cargo.lock',
 r'rust\dx-core\src\lib.rs', r'rust\dx-core\tests\stage1_contract.rs', r'tests\test_touch_stage6.py', r'tools\tmp\stage6-touch\old_reference.py', r'tools\tmp\stage6-touch\e2e_touch.py']
for rel in files:
    p = os.path.join(ROOT, rel); st = os.stat(p)
    P('SRC', rel, st.st_size, time.strftime('%Y-%m-%d %H:%M:%S', time.localtime(st.st_mtime)), sha(p))
P('--- unsafe scan dx-input/src')
base = os.path.join(ROOT, r'rust\dx-input\src')
for name in sorted(os.listdir(base)):
    if not name.endswith('.rs'): continue
    txt = open(os.path.join(base,name), encoding='utf-8').read()
    hits = [(i+1,l.strip()) for i,l in enumerate(txt.splitlines()) if 'unsafe' in l]
    P(name, 'unsafe_lines=', len(hits))
    if name != 'win32.rs':
        for i,l in hits: P('  NON_WIN32', i, l[:140])
P('--- Cargo.toml / lock diff')
git = r'D:\dsh projects\.tools\git\cmd\git.exe'
for args in [['status','--short'],['diff','--stat'],['diff','--','rust/dx-app/Cargo.toml','rust/Cargo.lock','rust/dx-input/Cargo.toml']]:
    r = subprocess.run([git]+args, cwd=ROOT, capture_output=True, text=True, encoding='utf-8')
    P('GIT', ' '.join(args), 'rc', r.returncode)
    P(r.stdout.strip())
    if r.stderr.strip(): P('ERR', r.stderr.strip())
P('--- dx-input Cargo.toml')
P(open(os.path.join(ROOT, r'rust\dx-input\Cargo.toml'), encoding='utf-8').read().strip())
P('--- contract log literal scan')
lits = [
 '触摸通道监听 127.0.0.1:', '触摸通道已连接: ', '触摸通道已断开', '触摸手势已被重置（', '连接结束', '控制窗口已关闭', '手机长时间没有动作', '触摸服务已停止', '新连接接管', '手机断开',
 '输入被系统吞掉，可能卡在拖动状态', '按住超过 ', '触摸坐标已跟随显示器移动到 ', '触摸控制已开启（点按/拖动/双指滚动/双指轻点=右键）', '触摸控制已关闭（画面照旧，手机上的触摸不再控制电脑）',
 '系统拒绝了触摸注入（SendInput 返回 0）：前台窗口的权限比本程序高。用管理员身份启动本程序就能解决，否则这个窗口上的触摸会一直没反应',
 '触摸被系统吞掉了（SendInput 说成功，光标不动）：Windows 可能卡在拖动状态，先松开左键再重试',
 '触摸认证失败: ', '触摸认证失败次数过多，暂停接受连接 10 秒', '旧版手机客户端（未认证）已连接: ', '（兼容模式放行）',
 '手机熄屏了 —— 画面会停在最后一帧，点亮手机即可恢复', '手机亮屏了', '手机上的 DroidExtend 被系统关闭了 —— 投屏已中断', '手机发来通知 ']
rs_texts = {}
for root, dirs, fs in os.walk(os.path.join(ROOT,'rust')):
    if 'target' in dirs: dirs.remove('target')
    for f in fs:
        if f.endswith('.rs'):
            p = os.path.join(root,f); rel = os.path.relpath(p, ROOT)
            rs_texts[rel] = open(p, encoding='utf-8', errors='replace').read()
for lit in lits:
    found = [rel for rel,t in rs_texts.items() if lit in t]
    P('LIT', 'OK' if found else 'MISSING', repr(lit), '::', ','.join(found[:6]))
P('--- evidence files')
ev = os.path.join(ROOT, r'tools\tmp\stage6-touch\evidence')
for entry in sorted(os.listdir(ev)):
    p = os.path.join(ev, entry)
    if os.path.isdir(p):
        rp = os.path.join(p,'report.json')
        extras = sorted(os.listdir(p))
        if os.path.exists(rp):
            j = json.load(open(rp, encoding='utf-8'))
            P('EVID', entry, 'ok=', j.get('ok'), 'sha=', (j.get('dx_app_info') or {}).get('sha256'), 'script_sha=', (j.get('dx_app_info') or {}).get('script_sha256'), 'checks=', len(j.get('checks',[])), 'report_mtime=', time.strftime('%H:%M:%S', time.localtime(os.stat(rp).st_mtime)), 'files=', len(extras))
        else:
            lr = os.path.join(p,'loopback_report.json')
            if os.path.exists(lr):
                j = json.load(open(lr, encoding='utf-8'))
                P('EVID', entry, 'loopback_report ok=', j.get('ok'), 'script_sha=', j.get('script_sha256'), 'checks=', len(j.get('checks',[])), 'files=', len(extras))
            else: P('EVID', entry, 'files=', extras[:8])
P('HAS_D6 failed_attempts', os.path.exists(os.path.join(ev,'failed_attempts')))
P('--- probe outputs')
for rel in [r'tools\tmp\stage6-verify\probes_out\probe_input_final.log', r'tools\tmp\stage6-verify\probes_out\session_probe_final.log', r'tools\tmp\stage6-verify\gates_final\py_test_touch_stage6.log', r'tools\tmp\stage6-verify\gates_final\py_old_reference.log', r'tools\tmp\stage6-verify\gates_final\py_e2e_loopback.log']:
    p = os.path.join(ROOT, rel)
    if os.path.exists(p):
        ls = open(p, encoding='utf-8', errors='replace').read().splitlines()
        P('LOG', rel, 'mtime', time.strftime('%H:%M:%S', time.localtime(os.stat(p).st_mtime)), 'tail=', ' | '.join(ls[-4:])[:500])
    else: P('LOG MISSING', rel)
open(os.path.join(ROOT, r'tools\tmp\stage6-verify\final_checks.txt'),'w',encoding='utf-8').write('\n'.join(out)+'\n')