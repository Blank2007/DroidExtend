import os, pathlib, shutil, subprocess, sys
ISCC = os.path.expandvars(r'%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe')
BASE = pathlib.Path(r'D:\probe_test\stage10-fixture')
RUN = BASE / 'run'
shutil.rmtree(RUN, ignore_errors=True)
RUN.mkdir(parents=True)
for name in ['old', 'new', 'ctrl']:
    p = subprocess.run([ISCC, '/Q', str(BASE / (name + '.iss'))], capture_output=True, timeout=120)
    print('compile', name, 'rc=', p.returncode, (p.stdout + p.stderr).decode('utf-8', 'replace')[-400:] if p.returncode else '')

def run_exe(exe, args):
    p = subprocess.run([str(exe)] + args, capture_output=True, timeout=180)
    return p.returncode, (p.stdout + p.stderr).decode('utf-8', 'replace')[-300:]

def scenario(label, new_name):
    app = RUN / label
    logs = RUN / (label + '-logs')
    logs.mkdir(parents=True)
    rc1, tail1 = run_exe(BASE / 'out' / 'old-setup.exe', ['/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/DIR=' + str(app), '/LOG=' + str(logs / 'install1.log')])
    (app / 'settings.json').write_text('{"keep":1}', encoding='utf-8')
    (app / 'DroidExtend.log').write_text('log', encoding='utf-8')
    (app / 'data_dir.txt').write_text('ptr', encoding='utf-8')
    internal_before = (app / '_internal' / 'python314.dll').exists()
    rc2, tail2 = run_exe(BASE / 'out' / (new_name + '-setup.exe'), ['/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/DIR=' + str(app), '/LOG=' + str(logs / 'install2.log')])
    internal_after = (app / '_internal').exists()
    settings_up = (app / 'settings.json').exists()
    unins = app / 'unins000.exe'
    rc3, tail3 = run_exe(unins, ['/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/LOG=' + str(logs / 'uninstall.log')]) if unins.exists() else (-1, 'no unins000.exe')
    settings_un = (app / 'settings.json').exists()
    log_un = (app / 'DroidExtend.log').exists()
    data_un = (app / 'data_dir.txt').exists()
    exe_un = (app / 'DroidExtend.exe').exists()
    raw = (logs / 'install2.log').read_bytes() if (logs / 'install2.log').exists() else b''
    log2 = raw.decode('utf-8', 'replace') if raw else ''
    mode_line = [l.strip() for l in log2.splitlines() if 'uninstall log' in l.lower()]
    print('SCENARIO', label, 'rc=', rc1, rc2, rc3)
    print('  internal_before=', internal_before, 'internal_after_upgrade=', internal_after, 'settings_after_upgrade=', settings_up)
    print('  settings_after_uninstall=', settings_un, 'log_after_uninstall=', log_un, 'data_dir_after_uninstall=', data_un, 'exe_after_uninstall=', exe_un)
    print('  uninstall_log_lines=', mode_line)
    if rc1 != 0 or rc2 != 0 or rc3 != 0:
        print('  TAILS', tail1, '|', tail2, '|', tail3)
    return dict(label=label, rc=[rc1, rc2, rc3], internal_before=internal_before, internal_after_upgrade=internal_after, settings_after_upgrade=settings_up, settings_after_uninstall=settings_un, log_after_uninstall=log_un, data_after_uninstall=data_un, exe_after_uninstall=exe_un, uninstall_log_lines=mode_line)

r1 = scenario('with_overwrite', 'new')
r2 = scenario('without_overwrite', 'ctrl')
ok = r1['internal_before'] and not r1['internal_after_upgrade'] and r1['settings_after_upgrade'] and r1['settings_after_uninstall'] and not r1['exe_after_uninstall'] and (r2['settings_after_uninstall'] is False)
print('EXPECTED: with_overwrite keeps settings + removes _internal; without_overwrite loses settings ->', 'OK' if ok else 'MISMATCH')
sys.exit(0 if ok else 2)