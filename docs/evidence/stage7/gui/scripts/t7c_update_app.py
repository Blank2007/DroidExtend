import sys, time, os, json, subprocess
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *
d = os.path.join(BASE, 'data4')
h = find(6); print('hwnd', h)
click(h, 993, 487); time.sleep(8.0); shot(h, 't7b_after_update.png')
time.sleep(4.0); shot(h, 't7b_streaming.png')
print('--- log:'); print(readlog(d)[-2500:])