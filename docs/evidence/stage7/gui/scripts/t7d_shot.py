import sys, time, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *
h = find(6); print('hwnd', h)
top(h); time.sleep(0.5); shot(h, 't7d_stream.png')
print('--- log tail:'); print(readlog(os.path.join(BASE,'data4'))[-1500:])