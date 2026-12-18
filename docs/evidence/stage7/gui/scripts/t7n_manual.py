import sys, time, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *
d = os.path.join(BASE, 'data4')
h = int(open(os.path.join(BASE, 't7l_hwnd.txt')).read())
click(h, 1020, 823); time.sleep(0.7)
click(h, 84, 430); time.sleep(1.0); shot(h, 't7n_manual_page.png')
print('done')