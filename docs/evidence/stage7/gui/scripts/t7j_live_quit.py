import sys, time, os, json, subprocess
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *
d = os.path.join(BASE, 'data4')
subprocess.run(['taskkill','/F','/IM','dx-app.exe'], capture_output=True); time.sleep(0.6)
p = launch(d)
h = find(12); print('hwnd', h, 'rect', rect(h))
time.sleep(5.5); top(h); time.sleep(0.4); shot(h, 't7j_main.png')
# dismiss firewall dialog if present: click its cancel button at screen coords
from PIL import Image
im = Image.open(os.path.join(BASE, 't7j_main.png')).convert('RGB')
print('pixel(700,350)=', im.getpixel((700,350)), 'pixel(1100,300)=', im.getpixel((1100,300)))
l,t,r,b = rect(h)
user32.SetCursorPos(l+1082, t+641); time.sleep(0.2); user32.mouse_event(2,0,0,0,0); user32.mouse_event(4,0,0,0,0); time.sleep(0.8)
top(h); time.sleep(0.4); shot(h, 't7j_dismissed.png')
im2 = Image.open(os.path.join(BASE, 't7j_dismissed.png')).convert('RGB'); print('after dismiss pixel(700,350)=', im2.getpixel((700,350)))
click(h, 1107, 285); time.sleep(7.0); shot(h, 't7j_stream.png')
print('--- log tail after start:'); print(readlog(d)[-1200:])
user32.PostMessageW(h, 0x0010, 0, 0); time.sleep(1.6); shot(h, 't7j_ask.png')
click(h, 825, 530); time.sleep(3.0)
print('window exists:', user32.IsWindow(h) != 0)
print('--- log tail after quit:'); print(readlog(d)[-1500:])