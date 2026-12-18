import sys, time, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *
d = os.path.join(BASE, 'data4')
h = find(6); top(h); time.sleep(0.4)
click(h, 1184, 281); time.sleep(2.0); shot(h, 't7h_stopped.png')
print('--- log tail after stop:'); print(readlog(d)[-1500:])
# close -> ask -> quit
user32.PostMessageW(h, 0x0010, 0, 0); time.sleep(1.6); shot(h, 't7h_ask_quit.png')
click(h, 816, 507); time.sleep(2.5)
print('window still exists:', user32.IsWindow(h) != 0, 'visible:', visible(h) if user32.IsWindow(h) else None)
print('--- log tail after quit:'); print(readlog(d)[-2500:])