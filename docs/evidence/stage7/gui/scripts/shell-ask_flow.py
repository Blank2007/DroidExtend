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
    user32.SetForegroundWindow(h); time.sleep(0.3)
    user32.SetCursorPos(l+rx, t+ry); time.sleep(0.15)
    user32.mouse_event(2,0,0,0,0); time.sleep(0.05); user32.mouse_event(4,0,0,0,0)
BASE=r'D:\probe_test\stage7\shell-smoke'; EXE=os.path.join(BASE,'dx-shell-smoke.exe'); LOG=os.path.join(BASE,'smoke_ask_flow.log')
env=os.environ.copy(); env['DX_SMOKE_LOG']=LOG; env['DX_SMOKE_DATA']=os.path.join(BASE,'data'); env['DX_SMOKE_CLOSE']='ask'
try: os.remove(LOG)
except FileNotFoundError: pass
p=subprocess.Popen([EXE], env=env, cwd=BASE)
hwnd=0; t0=time.time()
while time.time()-t0<12:
    hwnd=user32.FindWindowW(None,'DroidExtend')
    if hwnd: break
    time.sleep(0.1)
print('hwnd',hwnd,'in %.2fs'%(time.time()-t0)); time.sleep(2.8)
click(hwnd, 969, 540); time.sleep(1.5)
print('after terms click log:'); print(open(LOG,encoding='utf-8',errors='replace').read())
user32.PostMessageW(hwnd,0x0010,0,0); time.sleep(1.2)
l,t,r,b=rect(hwnd); print('rect',l,t,r,b)
ImageGrab.grab(bbox=(l,t,r,b)).save(os.path.join(BASE,'ask_close_modal.png'))
print('-- log after WM_CLOSE --'); print(open(LOG,encoding='utf-8',errors='replace').read())
print('poll', p.poll())
if p.poll() is None:
    user32.PostMessageW(hwnd,0x0010,0,0); time.sleep(1.5)
    print('-- log after 2nd WM_CLOSE --'); print(open(LOG,encoding='utf-8',errors='replace').read())
    print('poll', p.poll())
if p.poll() is None: p.kill()