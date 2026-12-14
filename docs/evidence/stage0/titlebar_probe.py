import ctypes, ctypes.wintypes as wt, sys, time, json, os
u = ctypes.windll.user32
g = ctypes.windll.gdi32
u.SetProcessDPIAware()

def find_window():
    res=[]
    PROC = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def cb(h,l):
        if u.IsWindowVisible(h):
            n=u.GetWindowTextLengthW(h)
            if n:
                b=ctypes.create_unicode_buffer(n+1); u.GetWindowTextW(h,b,n+1)
                if b.value=='DroidExtend':
                    pid=wt.DWORD(); u.GetWindowThreadProcessId(h, ctypes.byref(pid))
                    res.append((int(h), pid.value))
        return True
    u.EnumWindows(PROC(cb),0)
    return res[0] if res else (None,None)

def rect(h):
    r=wt.RECT(); u.GetWindowRect(h, ctypes.byref(r))
    return [r.left,r.top,r.right-r.left,r.bottom-r.top]

def cls(h):
    b=ctypes.create_unicode_buffer(256); u.GetClassNameW(h,b,256); return b.value

def children(h):
    out=[]
    PROC = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def cb(c,l):
        pid=wt.DWORD(); u.GetWindowThreadProcessId(c, ctypes.byref(pid))
        rgn = g.CreateRectRgn(0,0,0,0)
        kind = u.GetWindowRgn(c, rgn)
        rb = None
        if kind:
            r=wt.RECT(); g.GetRgnBox(rgn, ctypes.byref(r)); rb=[r.left,r.top,r.right,r.bottom]
        g.DeleteObject(rgn)
        out.append({'hwnd':int(c),'class':cls(c),'rect':rect(c),'pid':pid.value,'visible':bool(u.IsWindowVisible(c)),'rgn_type':kind,'rgn_box':rb})
        return True
    u.EnumChildWindows(h, PROC(cb), 0)
    return out

def cursor():
    p=wt.POINT(); u.GetCursorPos(ctypes.byref(p)); return (p.x,p.y)

def move(x,y):
    u.SetCursorPos(int(round(x)),int(round(y))); time.sleep(0.03)

def ldown(): u.mouse_event(0x0002,0,0,0,0)
def lup(): u.mouse_event(0x0004,0,0,0,0)
def rdown(): u.mouse_event(0x0008,0,0,0,0)
def rup(): u.mouse_event(0x0010,0,0,0,0)

def drag(p0,p1,steps=20):
    move(*p0); time.sleep(0.15); ldown(); time.sleep(0.15)
    for i in range(1,steps+1):
        t=i/steps; move(p0[0]+(p1[0]-p0[0])*t, p0[1]+(p1[1]-p0[1])*t)
    time.sleep(0.25); lup(); time.sleep(0.4)

def click(x,y,right=False):
    move(x,y); time.sleep(0.12)
    if right: rdown(); time.sleep(0.06); rup()
    else: ldown(); time.sleep(0.06); lup()
    time.sleep(0.35)

def dblclick(x,y):
    move(x,y); time.sleep(0.12)
    for _ in range(2): ldown(); time.sleep(0.04); lup(); time.sleep(0.07)
    time.sleep(0.6)

def hit(h, sx, sy):
    lp = (int(sy)<<16) | (int(sx)&0xFFFF)
    return int(u.SendMessageW(h, 0x0084, 0, lp))

def menu_windows():
    out=[]
    PROC = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def cb(h,l):
        if u.IsWindowVisible(h) and cls(h)=='#32768':
            out.append({'hwnd':int(h),'class':cls(h),'rect':rect(h)})
        return True
    u.EnumWindows(PROC(cb),0)
    return out

def main():
    h,pid=find_window()
    if not h:
        print(json.dumps({'ok':False,'err':'no window'})); return
    cmd=sys.argv[1] if len(sys.argv)>1 else 'inspect'
    out={'ok':True,'cmd':cmd,'hwnd':h,'pid':pid,'rect':rect(h),'zoomed':bool(u.IsZoomed(h)),'iconic':bool(u.IsIconic(h)),'cursor':cursor()}
    kids=children(h)
    out['children']=kids
    page=next((k for k in kids if k['class'].startswith('Chrome_WidgetWin_0')), None)
    if cmd=='inspect':
        r=rect(h)
        pts={'cap_left':(r[0]+120,r[1]+22),'cap_mid':(r[0]+500,r[1]+22),'cap_right_before_btns':(r[0]+r[2]-200,r[1]+22),'btn_zone':(r[0]+r[2]-40,r[1]+22),'client':(r[0]+500,r[1]+120)}
        out['hits']={}
        for name,(x,y) in pts.items():
            p=wt.POINT(x,y); u.WindowFromPoint(ctypes.byref(p));
            # window under point, then child chain
            top=int(u.WindowFromPoint(ctypes.byref(p)))
            chain=[]; cur=top
            while cur:
                chain.append({'hwnd':cur,'class':cls(cur),'rect':rect(cur)})
                cur=int(u.GetParent(cur))
            cp=wt.POINT(x-r[0], y-r[1])
            out['hits'][name]={'point':[x,y],'window':top,'class':cls(top),'top_ht':hit(h,x,y),'page_ht':(hit(page['hwnd'],x,y) if page else None),'chain':chain}
    elif cmd=='drag':
        dx=int(sys.argv[2]); dy=int(sys.argv[3]); offx=int(sys.argv[4]) if len(sys.argv)>4 else 500; offy=int(sys.argv[5]) if len(sys.argv)>5 else 22
        r0=rect(h); p0=(r0[0]+offx, r0[1]+offy); p1=(p0[0]+dx,p0[1]+dy)
        drag(p0,p1); out['before']=r0; out['after']=rect(h); out['p0']=p0; out['p1']=p1; out['delta']=[out['after'][0]-r0[0], out['after'][1]-r0[1]]
    elif cmd=='dblclick':
        offx=int(sys.argv[2]) if len(sys.argv)>2 else 500; offy=int(sys.argv[3]) if len(sys.argv)>3 else 22
        r0=rect(h); dblclick(r0[0]+offx,r0[1]+offy); out['before']=r0; out['after']=rect(h); out['zoomed_after']=bool(u.IsZoomed(h))
    elif cmd=='rclick':
        offx=int(sys.argv[2]) if len(sys.argv)>2 else 500; offy=int(sys.argv[3]) if len(sys.argv)>3 else 22
        r0=rect(h); click(r0[0]+offx, r0[1]+offy, right=True); time.sleep(0.5); out['menus']=menu_windows();
        # dismiss with Escape
        u.keybd_event(0x1B,0,0,0); time.sleep(0.05); u.keybd_event(0x1B,0,2,0); time.sleep(0.4); out['menus_after_esc']=menu_windows()
    elif cmd=='click':
        x=int(sys.argv[2]); y=int(sys.argv[3]); click(x,y); out['after']=rect(h); out['zoomed_after']=bool(u.IsZoomed(h)); out['iconic_after']=bool(u.IsIconic(h)); out['cursor_after']=cursor()
    elif cmd=='rawclick':
        x=int(sys.argv[2]); y=int(sys.argv[3]); click(x,y)
    elif cmd=='esc':
        u.keybd_event(0x1B,0,0,0); time.sleep(0.06); u.keybd_event(0x1B,0,2,0); time.sleep(0.3)
    elif cmd=='bring':
        # restore-and-raise even when another app holds the foreground lock
        u.ShowWindow(h, 6); time.sleep(0.3); u.ShowWindow(h, 9); time.sleep(0.3)
        k = ctypes.windll.kernel32
        fg = int(u.GetForegroundWindow())
        tf = u.GetWindowThreadProcessId(fg, None); tc = k.GetCurrentThreadId()
        u.AttachThreadInput(tc, tf, True)
        u.BringWindowToTop(h); u.SetForegroundWindow(h)
        u.AttachThreadInput(tc, tf, False); time.sleep(0.5)
        out['fg']=int(u.GetForegroundWindow()); out['after']=rect(h); out['zoomed']=bool(u.IsZoomed(h))
    elif cmd=='btn':
        which=sys.argv[2]
        page=next((k for k in kids if k['class'].startswith('Chrome_WidgetWin_0')), None)
        if not page: print(json.dumps({'ok':False,'err':'no page'})); return
        r=page['rect']; x=r[0]+r[2]-31; y=r[1]+22
        if which=='close': pass
        elif which=='max': x-=44
        elif which=='min': x-=90
        elif which=='gear': x-=136
        click(x,y); time.sleep(0.7)
        out['clicked']=[x,y]; out['after']=rect(h); out['zoomed_after']=bool(u.IsZoomed(h)); out['iconic_after']=bool(u.IsIconic(h)); out['cursor_after']=cursor()
    elif cmd=='restore':
        u.ShowWindow(h, 9); time.sleep(0.6); out['after']=rect(h); out['iconic_after']=bool(u.IsIconic(h)); out['zoomed_after']=bool(u.IsZoomed(h))
    elif cmd=='sc_restore':
        u.PostMessageW(h, 0x0112, 0xF120, 0); time.sleep(1.0); out['after']=rect(h); out['iconic_after']=bool(u.IsIconic(h)); out['zoomed_after']=bool(u.IsZoomed(h)); out['kids']=[{'cls':k['class'],'rect':k['rect']} for k in children(h)]
    elif cmd=='top':
        u.SetWindowPos(h, -1, 0,0,0,0, 0x0001|0x0002|0x0010); time.sleep(0.4); out['after']=rect(h)
    elif cmd=='untop':
        u.SetWindowPos(h, -2, 0,0,0,0, 0x0001|0x0002|0x0010); time.sleep(0.3)
    elif cmd=='shot':
        from PIL import ImageGrab
        path=sys.argv[2]
        ImageGrab.grab().save(path)
        out['shot']=path
    elif cmd=='rightclick':
        x=int(sys.argv[2]); y=int(sys.argv[3]); click(x,y,right=True); time.sleep(0.5); out['menus']=menu_windows()
    print(json.dumps(out, ensure_ascii=False))

main()