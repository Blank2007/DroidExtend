import sys, time, os, json
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *
d = os.path.join(BASE, 'data4')
def st():
    try: return json.load(open(os.path.join(d,'settings.json'), encoding='utf-8'))
    except Exception as e: return {'err': str(e)}
h = find(6); top(h); time.sleep(0.4)
click(h, 80, 258); time.sleep(0.8)
click(h, 392, 274); time.sleep(0.9); print('touch after 1st:', st().get('touch'))
click(h, 392, 274); time.sleep(0.9); print('touch after 2nd:', st().get('touch'))
click(h, 80, 346); time.sleep(0.8)
click(h, 458, 440); time.sleep(1.5); shot(h, 't7f_notify.png')
click(h, 1200, 122); time.sleep(1.2); shot(h, 't7f_main_after.png')
print('--- log tail:'); print(readlog(d)[-1800:])