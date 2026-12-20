import ctypes, ctypes.wintypes as wt, hashlib, sys
from pathlib import Path
from PIL import Image
user32 = ctypes.WinDLL('user32', use_last_error=True)
gdi32 = ctypes.WinDLL('gdi32', use_last_error=True)
shell32 = ctypes.WinDLL('shell32', use_last_error=True)
user32.GetIconInfo.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
user32.GetIconInfo.restype = wt.BOOL
gdi32.GetDIBits.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_uint, ctypes.c_uint, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_uint]
gdi32.GetDIBits.restype = ctypes.c_int
user32.GetDC.argtypes = [ctypes.c_void_p]
user32.GetDC.restype = ctypes.c_void_p
user32.ReleaseDC.argtypes = [ctypes.c_void_p, ctypes.c_void_p]

def render(hicon, size):
    class ICONINFO(ctypes.Structure):
        _fields_ = [('fIcon', wt.BOOL), ('xHotspot', wt.DWORD), ('yHotspot', wt.DWORD), ('hbmMask', ctypes.c_void_p), ('hbmColor', ctypes.c_void_p)]
    ii = ICONINFO()
    if not user32.GetIconInfo(ctypes.c_void_p(hicon), ctypes.byref(ii)) or not ii.hbmColor:
        return None
    class BIH(ctypes.Structure):
        _fields_ = [('biSize', wt.DWORD), ('biWidth', wt.LONG), ('biHeight', wt.LONG), ('biPlanes', wt.WORD), ('biBitCount', wt.WORD), ('biCompression', wt.DWORD), ('biSizeImage', wt.DWORD), ('biXPelsPerMeter', wt.LONG), ('biYPelsPerMeter', wt.LONG), ('biClrUsed', wt.DWORD), ('biClrImportant', wt.DWORD)]
    class BI(ctypes.Structure):
        _fields_ = [('bmiHeader', BIH), ('bmiColors', wt.DWORD * 3)]
    bi = BI(); bi.bmiHeader.biSize = ctypes.sizeof(BIH); bi.bmiHeader.biWidth = size; bi.bmiHeader.biHeight = -size; bi.bmiHeader.biPlanes = 1; bi.bmiHeader.biBitCount = 32
    buf = (ctypes.c_ubyte * (size*size*4))()
    hdc = user32.GetDC(None)
    n = gdi32.GetDIBits(hdc, ctypes.c_void_p(ii.hbmColor), 0, size, buf, ctypes.byref(bi), 0)
    user32.ReleaseDC(None, hdc)
    gdi32.DeleteObject(ctypes.c_void_p(ii.hbmMask)); gdi32.DeleteObject(ctypes.c_void_p(ii.hbmColor))
    raw = bytes(buf)
    rgba = bytearray(size*size*4)
    for i in range(0, len(raw), 4):
        rgba[i] = raw[i+2]; rgba[i+1] = raw[i+1]; rgba[i+2] = raw[i]; rgba[i+3] = raw[i+3]
    return bytes(rgba)

def ico_rgba(size):
    im = Image.open(r'D:\dsh projects\droid-extend\DroidExtend.ico')
    try: frame = im.ico.getimage((size, size))
    except Exception: frame = im
    return frame.convert('RGBA').tobytes()

path = sys.argv[1]
groups = shell32.ExtractIconExW(path, -1, None, None, 0)
big = ctypes.c_void_p(); small = ctypes.c_void_p()
n = shell32.ExtractIconExW(path, 0, ctypes.byref(big), ctypes.byref(small), 1)
print('groups', groups, 'extracted', n)
exp32 = ico_rgba(32); exp16 = ico_rgba(16)
rb = render(big.value, 32); rs = render(small.value, 16)
print('big_sha', hashlib.sha256(rb).hexdigest()[:16], 'ico32', hashlib.sha256(exp32).hexdigest()[:16], 'match', rb == exp32)
print('small_sha', hashlib.sha256(rs).hexdigest()[:16], 'ico16', hashlib.sha256(exp16).hexdigest()[:16], 'match', rs == exp16)
