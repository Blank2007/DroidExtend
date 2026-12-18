import sys, time, os, subprocess
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *
d = os.path.join(BASE, 'data4')
h = find(6); top(h); time.sleep(0.4)
before = len(readlog(d))
user32.PostMessageW(h, 0x0010, 0, 0); time.sleep(1.6)
shot(h, 't7g_ask_stream.png')
click(h, 714, 507); time.sleep(1.5)
print('after tray: visible=', visible(h), 'alive=', user32.IsWindow(h) != 0)
time.sleep(2.5)
log1 = readlog(d); print('log grew while hidden:', len(log1) - before)
print('hidden log present:', 'window hidden to tray' in log1, 'shutdown present:', 'shutdown reason' in log1)
# second instance
t0 = time.time(); p2 = launch(d); rc = p2.wait(timeout=10); print('instance2 exit', rc, 'in', round(time.time()-t0,2))
time.sleep(1.0)
print('after second: visible=', visible(h), 'foreground=', user32.GetForegroundWindow() == h)
top(h); time.sleep(0.5); shot(h, 't7g_restored_stream.png')
print('--- log tail:'); print(readlog(d)[-1200:])