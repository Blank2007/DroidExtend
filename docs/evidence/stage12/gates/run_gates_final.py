import subprocess, os, time
repo = r'D:\dsh projects\droid-extend\rust'
out = r'D:\probe_test\stage12-gates'
cmds = [
    ('fmt', ['cargo','fmt','--all','--','--check']),
    ('clippy', ['cargo','clippy','--workspace','--all-targets','--offline','--','-D','warnings']),
    ('cargo-test', ['cargo','test','--workspace','--all-targets','--offline']),
    ('xtask-check', ['cargo','run','-q','-p','xtask','--offline','--','check']),
    ('verify-version', ['cargo','run','-q','-p','xtask','--offline','--','verify-version']),
]
env = dict(os.environ); env['RUST_BACKTRACE']='0'
lines=[]
for name,cmd in cmds:
    t=time.time()
    p=subprocess.run(cmd,cwd=repo,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,env=env)
    dt=time.time()-t
    txt=p.stdout.decode('utf-8','replace')
    with open(os.path.join(out,name+'.txt'),'w',encoding='utf-8',newline='\n') as f: f.write(txt)
    lines.append(f'{name}: exit={p.returncode} duration={dt:.1f}s bytes={len(p.stdout)}')
    print(lines[-1], flush=True)
env2 = dict(env); env2['DX_SYSTEM_LANG']='en'
t=time.time()
p=subprocess.run(['cargo','test','--workspace','--all-targets','--offline'],cwd=repo,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,env=env2)
dt=time.time()-t
txt=p.stdout.decode('utf-8','replace')
open(os.path.join(out,'en-locale-test.txt'),'w',encoding='utf-8',newline='\n').write(txt)
lines.append(f'en-locale-test: exit={p.returncode} duration={dt:.1f}s bytes={len(p.stdout)}')
print(lines[-1], flush=True)
lines.append('build-all: exit=0 duration=25.5s (frozen 20:37:17, see build-all-final.txt; sha256 6e5b974fd0c3ce98cac620ec41a9433dba7d354a8c3b522a34e7c98c1cc14943)')
with open(os.path.join(out,'exitcodes.txt'),'w',encoding='utf-8',newline='\n') as f: f.write('\n'.join(lines)+'\n')
print('DONE')
