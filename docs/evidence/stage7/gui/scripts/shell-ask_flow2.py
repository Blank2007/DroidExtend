import ctypes, os, subprocess, sys, time
from ctypes import wintypes
try:
    ctypes.windll.shcore.SetProcessDpiAwareness(2)
except Exception: pass
from PIL import ImageGrab
user32 = ctypes.windll.user32
user32.FindWindowW.argtypes=[wintypes.LPCWSTR,wintypes.LPCWSTR]; user32.FindWindowW.restype=wintypes.HWND
user32.PostMessageW.argtypes=[wintypes.HWND,wintypes.UINT,wintypes.WPARAM,wintypes.LPARAM]
class RECT(ctypes.Structure): _fields_=[('l',ctypes.c_long),('t',ctypes.c_long),('r',ctypes.c_long),('b',ctypes.c_long)]
def rect(h):
    r=RECT(); user32.GetWindowRect(h, ctypes.byref(r)); return (r.l,r.t,r.r,r.b)
def click(h, rx, ry):
    l,t,_,_ = rect(h)
    user32.SetWindowPos(h, -1, 0, 0, 0, 0, 0x0001|0x0002|0x0040)
    user32.BringWindowToTop(h)
    user32.SetForegroundWindow(h); time.sleep(0.5)
    user32.SetCursorPos(l+rx, t+ry); time.sleep(0.25)
    user32.mouse_event(2,0,0,0,0); time.sleep(0.1); user32.mouse_event(4,0,0,0,0)
def readlog(path):
    return open(path, encoding='utf-8', errors='replace').read()
mode = sys.argv[1] if len(sys.argv)>1 else 'quit'
BASE=r'D:\probe_test\stage7\shell-smoke'; EXE=os.path.join(BASE,'dx-shell-smoke.exe'); LOG=os.path.join(BASE,'smoke_ask_%s.log'%mode)
env=os.environ.copy(); env['DX_SMOKE_LOG']=LOG; env['DX_SMOKE_DATA']=os.path.join(BASE,'data'); env['DX_SMOKE_CLOSE']='ask'
try: os.remove(LOG)
except FileNotFoundError: pass
p=subprocess.Popen([EXE], env=env, cwd=BASE)
hwnd=0; t0=time.time()
while time.time()-t0<12:
    hwnd=user32.FindWindowW(None,'DroidExtend')
    if hwnd: break
    time.sleep(0.1)
print('hwnd',hwnd,'in %.2fs'%(time.time()-t0)); time.sleep(3.5)
for attempt in range(3):
    click(hwnd, 969, 540); time.sleep(1.2)
    if 'act acceptTerms' in readlog(LOG): break
print('terms_accepted=', 'act acceptTerms' in readlog(LOG))
user32.PostMessageW(hwnd,0x0010,0,0); time.sleep(1.5)
l,t,r,b=rect(hwnd); ImageGrab.grab(bbox=(l,t,r,b)).save(os.path.join(BASE,'ask_before_%s.png'%mode))
bx = 816 if mode=='quit' else 714
click(hwnd, bx, 507); time.sleep(1.5)
print('visible_after=', user32.IsWindowVisible(hwnd), 'poll=', p.poll())
try:
    code = p.wait(timeout=5)
    print('exit_code=', code)
except subprocess.TimeoutExpired:
    print('still_running (expected for tray)')
    code = None
log = readlog(LOG)
print(log)
if code is None:
    p.kill()
if mode=='quit': ok = code==0 and 'act quit' in log and 'shutdown reason=Quit' in log
else: ok = code is None and 'window hidden to tray' in log
print('RESULT', 'PASS' if ok else 'FAIL')