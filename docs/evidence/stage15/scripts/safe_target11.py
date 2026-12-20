# -*- coding: utf-8 -*-
import ctypes, json, os, sys, time
try:
    ctypes.windll.shcore.SetProcessDpiAwareness(2)
except Exception:
    pass
import tkinter as tk
out = sys.argv[1]
X, Y, W, H = 1700, 180, 760, 1080
root = tk.Tk()
root.overrideredirect(True)
root.attributes('-topmost', True)
root.geometry('%dx%d+%d+%d' % (W, H, X, Y))
root.configure(bg='#00c853')
lbl = tk.Label(root, text='TOUCH TARGET', font=('Segoe UI', 34, 'bold'), bg='#00c853', fg='white')
lbl.pack(expand=True)
def rec(kind, e):
    # e.x/e.y are relative to the widget that received the event (the Label
    # child when a click lands on it), so use the absolute screen coordinates.
    rx, ry = root.winfo_rootx(), root.winfo_rooty()
    r = {'t': round(time.time(), 3), 'event': kind, 'client_x': e.x_root - rx, 'client_y': e.y_root - ry, 'screen_x': e.x_root, 'screen_y': e.y_root, 'widget': str(e.widget)}
    with open(out, 'a', encoding='utf-8') as f:
        f.write(json.dumps(r) + '\n')
root.bind_all('<Button-1>', lambda e: rec('click', e))
root.bind_all('<Double-1>', lambda e: rec('dblclick', e))
root.bind_all('<Button-3>', lambda e: rec('rclick', e))
root.bind_all('<B1-Motion>', lambda e: rec('drag', e))
root.bind_all('<ButtonRelease-1>', lambda e: rec('release', e))
root.update_idletasks()
with open(out + '.ready', 'w') as f:
    f.write('%d,%d,%d,%d' % (root.winfo_rootx(), root.winfo_rooty(), W, H))
root.mainloop()