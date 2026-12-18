import sys, time, os, json, subprocess
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *
d = os.path.join(BASE, 'data4')
def st():
    return json.load(open(os.path.join(d,'settings.json'), encoding='utf-8'))
print('window before:', st().get('window'))
def run_once(tag):
    p = launch(d)
    h = find(12); time.sleep(5.2); top(h); time.sleep(0.4)
    r = rect(h); print(tag, 'hwnd', h, 'rect', r, 'size', r[2]-r[0], r[3]-r[1])
    shot(h, 't7k_' + tag + '_main.png')
    user32.PostMessageW(h, 0x0010, 0, 0); time.sleep(1.7); shot(h, 't7k_' + tag + '_ask.png')
    r = rect(h); w = r[2]-r[0]; hh = r[3]-r[1]
    x = w//2 + 182; y = hh//2 + 83
    print(tag, 'click quit at', x, y)
    click(h, x, y); time.sleep(3.0)
    print(tag, 'exited:', not user32.IsWindow(h), 'window saved:', st().get('window'))
    print(tag, 'log tail:', readlog(d)[-260:].replace(chr(10), ' | '))
run_once('A')
run_once('B')