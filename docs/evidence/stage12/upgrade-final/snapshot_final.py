import json, os, subprocess, hashlib, sys
OUT = r'D:\probe_test\stage12-upgrade\final'
os.makedirs(OUT, exist_ok=True)
T = r'D:\DroidExtend'
KEY = r'HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\{7C4E1A62-9D3B-4F58-9E21-5B7A0C3D6E14}_is1'
def reg():
    p = subprocess.run(['reg','query',KEY], capture_output=True, text=True)
    return p.stdout
def dirlist():
    out = []
    for d,_,fs in os.walk(T):
        for f in fs:
            fp = os.path.join(d,f)
            out.append({'rel': os.path.relpath(fp,T), 'size': os.path.getsize(fp)})
    return sorted(out, key=lambda x: x['rel'])
def sha(fp):
    return hashlib.sha256(open(fp,'rb').read()).hexdigest()
tag = sys.argv[1] if len(sys.argv)>1 else 'before'
data = {
  'tag': tag,
  'exe_size': os.path.getsize(os.path.join(T,'DroidExtend.exe')),
  'exe_sha256': sha(os.path.join(T,'DroidExtend.exe')),
  'files': dirlist(),
  'reg': reg(),
  'settings': open(os.path.join(T,'settings.json'),'rb').read().decode('utf-8'),
  'unins_dat_size': os.path.getsize(os.path.join(T,'unins000.dat')),
  'unins_dat_sha256': sha(os.path.join(T,'unins000.dat')),
}
json.dump(data, open(os.path.join(OUT, tag+'.json'),'w',encoding='utf-8'), ensure_ascii=False, indent=2)
print(tag, 'files=', len(data['files']), 'exe=', data['exe_size'], data['exe_sha256'][:16], 'unins=', data['unins_dat_size'])
