import sys, time, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *
d = os.path.join(BASE, 'data4')
h = int(open(os.path.join(BASE, 't7l_hwnd.txt')).read())
click(h, 1018, 824); time.sleep(0.7)
user32.PostMessageW(h, 0x0010, 0, 0); time.sleep(1.5); shot(h, 't7z_askclose.png')
r = rect(h); w = r[2]-r[0]; hh = r[3]-r[1]
click(h, w//2+182, hh//2+83); time.sleep(2.5)
print('alive_after_quit:', bool(user32.IsWindow(h)))
print('log tail:', readlog(d)[-420:].replace(chr(10),' | '))