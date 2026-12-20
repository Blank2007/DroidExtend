import os, sys, json, time, socket, subprocess, hashlib, ctypes, shutil
from datetime import datetime
ROOT = r'D:\probe_test\stage15\upgrade'
APP = r'D:\DroidExtend'
SETUP = r'D:\dsh projects\droid-extend\dist\DroidExtend-Setup-3.2.1.exe'
PUB_LNK = r'C:\Users\Public\Desktop\DroidExtend.lnk'
USR_LNK = r'C:\Users\15530\Desktop\DroidExtend.lnk'
SM_DIR = r'C:\ProgramData\Microsoft\Windows\Start Menu\Programs\DroidExtend'
UNINST = r'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{7C4E1A62-9D3B-4F58-9E21-5B7A0C3D6E14}_is1'
os.makedirs(ROOT, exist_ok=True)
def sha(p):
    h = hashlib.sha256()
    with open(p,'rb') as f:
        for b in iter(lambda: f.read(1<<20), b''): h.update(b)
    return h.hexdigest()
def ps(cmd):
    r = subprocess.run(['powershell','-NoProfile','-NonInteractive','-Command', cmd], capture_output=True)
    return r.stdout.decode('utf-8','replace').strip(), r.stderr.decode('utf-8','replace').strip()
def lnk(path):
    out, err = ps("$ErrorActionPreference='Stop'; try { $sh=New-Object -ComObject WScript.Shell; $s=$sh.CreateShortcut('%s'); @{exists=$true;target=$s.TargetPath;args=$s.Arguments;wd=$s.WorkingDirectory;icon=$s.IconLocation;desc=$s.Description}|ConvertTo-Json -Compress } catch { @{exists=$false;error=$_.Exception.Message}|ConvertTo-Json -Compress }" % path.replace("'","''"))
    try: return json.loads(out) if out else {'exists': False, 'raw': out, 'err': err}
    except Exception: return {'exists': False, 'raw': out, 'err': err}
def reg():
    out, err = ps("try { $v=Get-ItemProperty '%s'; @{exists=$true;app_path=$v.'App Path';install_location=$v.InstallLocation;display_version=$v.DisplayVersion;tasks=$v.'Selected Tasks';deselected=$v.'Deselected Tasks';uninstall=$v.UninstallString}|ConvertTo-Json -Compress } catch { @{exists=$false;error=$_.Exception.Message}|ConvertTo-Json -Compress }" % UNINST)
    try: return json.loads(out) if out else {'exists': False, 'raw': out, 'err': err}
    except Exception: return {'exists': False, 'raw': out, 'err': err}
def icon_count(exe):
    n = ctypes.windll.shell32.ExtractIconExW(exe, -1, None, None, 0)
    return int(n)
def snapshot(label):
    files = {}
    if os.path.isdir(APP):
        for name in sorted(os.listdir(APP)):
            p = os.path.join(APP, name)
            if os.path.isfile(p):
                st = os.stat(p)
                files[name] = {'size': st.st_size, 'mtime': datetime.fromtimestamp(st.st_mtime).strftime('%Y-%m-%d %H:%M:%S')}
    exe = os.path.join(APP, 'DroidExtend.exe')
    if os.path.isfile(exe):
        files['DroidExtend.exe']['sha256'] = sha(exe)
        files['DroidExtend.exe']['icon_count'] = icon_count(exe)
    dirs = {'d_root': [], 'local_programs': [], 'local_droid': []}
    for d, key in [('D:\\','d_root'), (r'C:\Users\15530\AppData\Local\Programs','local_programs'), (r'C:\Users\15530\AppData\Local','local_droid')]:
        try:
            for n in sorted(os.listdir(d)):
                p = os.path.join(d, n)
                if os.path.isdir(p) and ('Droid' in n or 'droidextend' in n.lower()): dirs[key].append(p)
        except Exception as e: dirs[key] = ['ERR ' + str(e)]
    return {'label': label, 'files': files, 'dirs': dirs, 'public_desktop_lnk': lnk(PUB_LNK), 'user_desktop_lnk': lnk(USR_LNK), 'start_menu': {n: lnk(os.path.join(SM_DIR, n)) for n in (os.listdir(SM_DIR) if os.path.isdir(SM_DIR) else [])}, 'registry': reg()}
def admin(argv, cwd, timeout):
    s = socket.create_connection(('127.0.0.1', 47123), timeout=10)
    s.sendall((json.dumps({'argv': argv, 'cwd': cwd, 'timeout': timeout}) + '\n').encode('utf-8'))
    buf = b''
    s.settimeout(timeout + 30)
    while b'\n' not in buf:
        chunk = s.recv(65536)
        if not chunk: break
        buf += chunk
    s.close()
    txt = buf.decode('utf-8', 'replace').strip()
    try: return json.loads(txt.splitlines()[-1])
    except Exception: return {'raw': txt}
log = open(os.path.join(ROOT, 'probe.log'), 'w', encoding='utf-8')
def say(*a):
    line = ' '.join(str(x) for x in a)
    print(line); log.write(datetime.now().strftime('%H:%M:%S ') + line + '\n'); log.flush()
res = {'started_at': datetime.now().isoformat(timespec='seconds'), 'setup': SETUP, 'setup_size': os.path.getsize(SETUP), 'setup_sha256': sha(SETUP), 'checks': {}}
chk = res['checks']
smart = None
try:
    pre = snapshot('pre')
    res['pre'] = pre
    say('PRE exe=', pre['files'].get('DroidExtend.exe'), 'reg=', pre['registry'].get('display_version'), 'lnk=', pre['public_desktop_lnk'], 'dirs=', pre['dirs'])
    chk['pre_320_installed'] = pre['files'].get('DroidExtend.exe',{}).get('sha256') == 'd8b829f3b6cc9d04b792749fe925ccccb63d947eca0037d23fcdaf0a13b002fb'
    chk['pre_desktop_lnk_args_empty'] = pre['public_desktop_lnk'].get('args','') == ''
    setup_log = os.path.join(ROOT, 'setup-install.log')
    if os.path.exists(setup_log): os.remove(setup_log)
    t0 = time.time()
    say('RUN setup elevated (no /DIR) ...')
    r = admin([SETUP, '/SILENT', '/NORESTART', '/LOG=' + setup_log], ROOT, 300)
    res['setup_result'] = r; res['setup_seconds'] = round(time.time()-t0, 2)
    say('SETUP result=', r, 'in', res['setup_seconds'], 's')
    time.sleep(2)
    post = snapshot('post')
    res['post'] = post
    say('POST exe=', post['files'].get('DroidExtend.exe'), 'reg=', post['registry'].get('display_version'), 'lnk=', post['public_desktop_lnk'], 'startmenu=', post['start_menu'])
    chk['setup_exit_zero'] = bool(r.get('rc') == 0 or r.get('returncode') == 0 or (isinstance(r.get('result'), dict) and r['result'].get('returncode') == 0))
    exe_ok = post['files'].get('DroidExtend.exe',{}).get('sha256') == '8789a59d3da8eb8241907a6133ac83aa51660f146a91d310ee5b556520a3c407'
    chk['installed_exe_is_321'] = exe_ok
    chk['installed_in_previous_dir'] = exe_ok and os.path.isfile(os.path.join(APP,'unins000.exe'))
    chk['registry_321'] = post['registry'].get('display_version') == '3.2.1'
    chk['install_location_unchanged'] = str(post['registry'].get('install_location','')).rstrip('\\').lower() == APP.lower()
    chk['desktop_lnk_args_gui'] = post['public_desktop_lnk'].get('args','').strip() == 'gui'
    chk['desktop_lnk_target'] = str(post['public_desktop_lnk'].get('target','')).lower() == os.path.join(APP,'DroidExtend.exe').lower()
    chk['desktop_lnk_icon'] = 'DroidExtend.ico' in str(post['public_desktop_lnk'].get('icon',''))
    chk['installed_exe_has_icon'] = post['files'].get('DroidExtend.exe',{}).get('icon_count',0) >= 1
    new_dirs = [p for p in post['dirs'].get('local_programs',[]) if p not in pre['dirs'].get('local_programs',[])]
    chk['no_new_programs_dir'] = len(new_dirs) == 0
    res['new_dirs_under_local_programs'] = new_dirs
    # start menu gui arg
    sm = post['start_menu']
    sm_main = [v for k,v in sm.items() if k == 'DroidExtend.lnk']
    chk['startmenu_main_gui'] = bool(sm_main) and sm_main[0].get('args','').strip() == 'gui'
    # inno setup log content
    try:
        sl = open(setup_log, 'rb').read().decode('utf-16','replace') if open(setup_log,'rb').read(2) == b'\xff\xfe' else open(setup_log,'rb').read().decode('utf-8','replace')
    except Exception as e:
        sl = 'ERR ' + str(e)
    res['setup_log_tail'] = sl[-1800:]
    chk['setup_log_destdir'] = ('Dest filename' in sl or 'Default directory' in sl or 'DestDir' in sl or APP.lower() in sl.lower())
    # launch installed 3.2.1 non-elevated
    data_dir = os.path.join(ROOT, 'data')
    if os.path.isdir(data_dir): shutil.rmtree(data_dir)
    os.makedirs(data_dir, exist_ok=True)
    env = dict(os.environ); env['DX_NO_ELEVATE']='1'; env['DX_INSTANCE_SUFFIX']='upg'; env['DX_TEST_AUTO_QUIT_MS']='9000'
    t1 = time.time()
    p = subprocess.Popen([os.path.join(APP,'DroidExtend.exe'), '--no-elevate', '--data-dir', data_dir], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try: rc = p.wait(timeout=40)
    except subprocess.TimeoutExpired:
        p.kill(); rc = 'TIMEOUT'
    res['launch'] = {'rc': rc, 'seconds': round(time.time()-t1,2), 'pid': p.pid}
    say('LAUNCH installed exe rc=', rc, 'in', res['launch']['seconds'], 's')
    logp = os.path.join(data_dir, 'DroidExtend.log')
    txt = open(logp, 'r', encoding='utf-8', errors='replace').read() if os.path.isfile(logp) else ''
    res['launch']['log_lines'] = txt.splitlines()[-12:]
    chk['launched_exe_reports_321'] = 'DroidExtend v3.2.1 启动' in txt
    chk['launched_exe_clean_exit'] = rc == 0 and '收尾完成，退出。' in txt
    # exe version output
    v = subprocess.run([os.path.join(APP,'DroidExtend.exe'), '--version'], capture_output=True, timeout=20)
    res['version_output'] = v.stdout.decode('utf-8','replace').strip()
    chk['version_output_321'] = '3.2.1' in res['version_output']
except Exception as e:
    import traceback
    res['error'] = traceback.format_exc()
    say('ERROR', res['error'])
finally:
    res['finished_at'] = datetime.now().isoformat(timespec='seconds')
    res['passed'] = sum(1 for v in chk.values() if v)
    res['total'] = len(chk)
    res['all_ok'] = all(chk.values()) and 'error' not in res
    json.dump(res, open(os.path.join(ROOT, 'result.json'), 'w', encoding='utf-8'), ensure_ascii=False, indent=2)
    say('RESULT', res['passed'], '/', res['total'], 'all_ok=', res['all_ok'])
    log.close()
