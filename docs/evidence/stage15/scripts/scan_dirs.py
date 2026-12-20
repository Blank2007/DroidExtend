import os, time, datetime
roots = ['C:\\Users\\15530', 'C:\\ProgramData', 'C:\\Users\\Public', 'D:\\', 'C:\\']
hits = []
today = datetime.date(2026, 12, 20)
for root in roots:
    try:
        for e in os.scandir(root):
            if not e.is_dir(follow_symlinks=False): continue
            name = e.name.lower()
            try: st = e.stat()
            except OSError: continue
            ctime = datetime.datetime.fromtimestamp(st.st_ctime)
            if 'droid' in name or ctime.date() >= datetime.date(2026, 12, 19):
                hits.append((root, e.name, ctime.strftime('%Y-%m-%d %H:%M:%S'), datetime.datetime.fromtimestamp(st.st_mtime).strftime('%Y-%m-%d %H:%M:%S')))
    except OSError as ex:
        hits.append((root, 'ERR ' + str(ex), '', ''))
for h in hits: print(h)
print('--- deep user profile look for droid dirs')
for base, dirs, files in os.walk(r'C:\Users\15530', topdown=True):
    depth = base.count(os.sep) - 2
    if depth > 4: dirs[:] = []
    dirs[:] = [d for d in dirs if d not in ('AppData',)] if depth == 0 else dirs
    if 'droid' in os.path.basename(base).lower():
        print('DIR', base)
for base, dirs, files in os.walk(r'C:\Users\15530\AppData', topdown=True):
    depth = base.count(os.sep) - 5
    if depth > 3: dirs[:] = []
    for d in list(dirs):
        if 'droid' in d.lower(): print('APPDATA DIR', os.path.join(base, d))
