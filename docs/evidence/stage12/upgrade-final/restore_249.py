import json, os, shutil, subprocess, sys, time

BACKUP = r'D:\probe_test\backup-2.4.9'
TARGET = r'D:\DroidExtend'

def restore_249():
    # stop any running DroidExtend first
    subprocess.run(['taskkill','/F','/IM','DroidExtend.exe'], capture_output=True)
    time.sleep(0.5)
    p = subprocess.run(['robocopy', BACKUP, TARGET, '/MIR', '/NFL', '/NDL', '/NJH', '/NJS', '/NP'], capture_output=True, text=True)
    print('robocopy rc', p.returncode)
    exe = os.path.join(TARGET, 'DroidExtend.exe')
    import hashlib
    h = hashlib.sha256(open(exe,'rb').read()).hexdigest()
    print('restored exe', os.path.getsize(exe), h)
    return p.returncode, os.path.getsize(exe), h

if __name__ == '__main__':
    restore_249()
