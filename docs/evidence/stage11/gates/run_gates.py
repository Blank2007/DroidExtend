import subprocess, os, sys, time, json
repo = r'D:\dsh projects\droid-extend\rust'
out = r'D:\probe_test\stage11-gates'
cmds = [
    ('fmt', ['cargo','fmt','--all','--','--check']),
    ('clippy', ['cargo','clippy','--workspace','--all-targets','--offline','--','-D','warnings']),
    ('cargo-test', ['cargo','test','--workspace','--all-targets','--offline']),
    ('xtask-check', ['cargo','run','-q','-p','xtask','--offline','--','check']),
    ('verify-version', ['cargo','run','-q','-p','xtask','--offline','--','verify-version']),
]
env = dict(os.environ)
env['RUST_BACKTRACE']='0'
lines=[]
for name,cmd in cmds:
    t=time.time()
    p=subprocess.run(cmd,cwd=repo,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,env=env)
    dt=time.time()-t
    txt=p.stdout.decode('utf-8','replace')
    with open(os.path.join(out,name+'.txt'),'w',encoding='utf-8',newline='\n') as f: f.write(txt)
    lines.append(f'{name}: exit={p.returncode} duration={dt:.1f}s bytes={len(p.stdout)}')
    print(lines[-1], flush=True)
with open(os.path.join(out,'exitcodes.txt'),'w',encoding='utf-8',newline='\n') as f: f.write('\n'.join(lines)+'\n')
print('DONE')