import json, subprocess, hashlib, os, time, re, shutil
BASE=r'D:/probe_test/stage3_real'; REPO=r'D:/dsh projects/droid-extend'; ADB=REPO+'/tools/platform-tools/adb.exe'
def sha(p):
    h=hashlib.sha256(); f=open(p,'rb');
    while True:
        b=f.read(1<<20)
        if not b: break
        h.update(b)
    f.close(); return h.hexdigest()
def run(cmd, timeout=30):
    p=subprocess.run(cmd, capture_output=True, timeout=timeout); return p.returncode, p.stdout.decode('utf-8','replace').strip()
def adb(*a, timeout=25):
    return run([ADB,'-s','d1de99c4',*a], timeout)
env={}
env['taken_at']=time.strftime('%Y-%m-%d %H:%M:%S')
env['dx_app']={'path':BASE+'/dx-app.exe','size':os.path.getsize(BASE+'/dx-app.exe'),'sha256':sha(BASE+'/dx-app.exe')}
env['replay_1080p60']={'path':BASE+'/replay-1080p60-4s.h264','size':os.path.getsize(BASE+'/replay-1080p60-4s.h264'),'sha256':sha(BASE+'/replay-1080p60-4s.h264')}
env['fixture_replay_320x180']={'path':REPO+'/tests/fixtures/stage3/replay-320x180-2s.h264','size':os.path.getsize(REPO+'/tests/fixtures/stage3/replay-320x180-2s.h264'),'sha256':sha(REPO+'/tests/fixtures/stage3/replay-320x180-2s.h264')}
env['dist_apk']={'path':REPO+'/dist/DroidExtend.apk','size':os.path.getsize(REPO+'/dist/DroidExtend.apk'),'sha256':sha(REPO+'/dist/DroidExtend.apk')}
env['old_install']={'exe_sha256':sha(r'D:/DroidExtend/DroidExtend.exe'),'apk_sha256':sha(r'D:/DroidExtend/dist/DroidExtend.apk'),'settings_sha256':sha(r'D:/DroidExtend/settings.json'),'settings_size':os.path.getsize(r'D:/DroidExtend/settings.json')}
rc,o=adb('shell','getprop','ro.build.version.release'); env['phone']={'android_release':o}
rc,o=adb('shell','getprop','ro.build.version.sdk'); env['phone']['sdk']=o
rc,o=adb('shell','getprop','ro.product.model'); env['phone']['model']=o
rc,o=adb('shell','getprop','ro.product.brand'); env['phone']['brand']=o
rc,o=adb('shell','getprop','ro.serialno'); env['phone']['serial']=o
rc,o=adb('shell','dumpsys','package','com.droidextend'); m=re.search(r'versionCode=(\d+)\s+versionName=(\S+)',o); env['phone']['installed']= {'versionCode':int(m.group(1)),'versionName':m.group(2)} if m else None
rc,o=adb('reverse','--list'); env['phone']['reverse']=[l.strip() for l in o.splitlines() if l.strip()]
rc,o=run([ADB,'version']); env['adb_version']=o.splitlines()[0] if o else ''
rc,o=adb('shell','wm','size'); env['phone']['wm_size']=o
rc,o=run([r'D:/dsh projects/droid-extend/tools/ffmpeg/bin/ffmpeg.exe','-version']); env['ffmpeg_version']=o.splitlines()[0] if o else ''
env['os']=run(['powershell.exe','-NoProfile','-Command','(Get-CimInstance Win32_OperatingSystem).Caption+" "+(Get-CimInstance Win32_OperatingSystem).Version'])[1]
env['cpu_logical']=os.cpu_count()
json.dump(env, open(BASE+'/real-environment.json','w',encoding='utf-8'), ensure_ascii=False, indent=2)
print(json.dumps(env, ensure_ascii=False, indent=2))