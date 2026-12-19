import os, subprocess, sys, re, datetime
from pathlib import Path
REPO = Path(r'D:\dsh projects\droid-extend')
RUST = REPO / 'rust'
OUT = Path(r'D:\probe_test\stage13\gates')
OUT.mkdir(parents=True, exist_ok=True)
cmds = [
    ('fmt', ['cargo','fmt','--all','--','--check'], {}),
    ('clippy', ['cargo','clippy','--offline','--workspace','--all-targets','--','-D','warnings'], {}),
    ('tests', ['cargo','test','--offline','--workspace'], {}),
    ('xtask-check', ['cargo','run','--offline','-p','xtask','--','check'], {}),
    ('verify-version', ['cargo','run','--offline','-p','xtask','--','verify-version'], {}),
    ('tests-en', ['cargo','test','--offline','--workspace'], {'DX_SYSTEM_LANG':'en'}),
]
summary = {}
for name, cmd, extra in cmds:
    env = os.environ.copy()
    env.update(extra)
    t0 = datetime.datetime.now().strftime('%H:%M:%S')
    p = subprocess.run(cmd, cwd=str(RUST), env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    text = p.stdout.decode('utf-8', errors='replace')
    log = OUT / (name + '.log')
    log.write_text('=== ' + name + ' (' + t0 + ') exit=' + str(p.returncode) + ' ===\n' + text, encoding='utf-8')
    passed = failed = ignored = suites = 0
    for m in re.finditer(r'test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored', text):
        suites += 1; passed += int(m.group(1)); failed += int(m.group(2)); ignored += int(m.group(3))
    summary[name] = (p.returncode, suites, passed, failed, ignored)
    print(name, 'exit=' + str(p.returncode), 'suites=' + str(suites), 'passed=' + str(passed), 'failed=' + str(failed), 'ignored=' + str(ignored), flush=True)
(OUT / 'summary.txt').write_text('\n'.join(k + ': exit=' + str(v[0]) + ' suites=' + str(v[1]) + ' passed=' + str(v[2]) + ' failed=' + str(v[3]) + ' ignored=' + str(v[4]) for k, v in summary.items()) + '\n', encoding='utf-8')
for name in ('xtask-check',):
    text = (OUT / (name + '.log')).read_text(encoding='utf-8')
    print('--- ' + name + ' summary lines ---')
    for line in text.splitlines():
        if any(w in line for w in ('PASS', 'FAIL', 'version check', 'suites', 'passed', 'failed', 'ignored')):
            print(line)