import struct, sys
from pathlib import Path

def parse_ico(data):
    reserved, typ, count = struct.unpack_from('<HHH', data, 0)
    assert reserved == 0 and typ == 1, 'not an ICO'
    entries = []
    for i in range(count):
        w, h, colors, res, planes, bpp, size, off = struct.unpack_from('<BBBBHHII', data, 6 + i*16)
        entries.append({'w': w, 'h': h, 'colors': colors, 'planes': planes, 'bpp': bpp, 'size': size, 'data': data[off:off+size]})
    return entries

def build_res(ico_path):
    ico = parse_ico(Path(ico_path).read_bytes())
    out = bytearray()
    def header(datasize, typ, name, flags, lang):
        return struct.pack('<IIHHHHIHHII', datasize, 32, 0xFFFF, typ, 0xFFFF, name, 0, flags, lang, 0, 0)
    out += header(0, 0, 0, 0, 0)
    assert len(out) == 32
    for i, e in enumerate(ico, start=1):
        out += header(len(e['data']), 3, i, 0x1030, 0x0409)
        out += e['data']
        while len(out) % 4: out.append(0)
    grp = bytearray(struct.pack('<HHH', 0, 1, len(ico)))
    for i, e in enumerate(ico, start=1):
        grp += struct.pack('<BBBBHHIH', e['w'], e['h'], e['colors'], 0, e['planes'], e['bpp'], len(e['data']), i)
    grp = bytes(grp)
    out += header(len(grp), 14, 1, 0x1030, 0x0409)
    out += grp
    while len(out) % 4: out.append(0)
    return bytes(out)

if __name__ == '__main__':
    src = sys.argv[1]; dst = sys.argv[2]
    res = build_res(src)
    Path(dst).write_bytes(res)
    print('wrote', dst, len(res), 'bytes')
