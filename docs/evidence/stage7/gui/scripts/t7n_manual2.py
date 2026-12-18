import sys, time, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *
d = os.path.join(BASE, 'data4')
h = int(open(os.path.join(BASE, 't7l_hwnd.txt')).read())
click(h, 452, 367); time.sleep(1.4); shot(h, 't7n_manual_modal.png')
print('manual modal shot')