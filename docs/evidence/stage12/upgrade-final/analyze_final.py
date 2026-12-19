import json, os, hashlib, re
OUT = r'D:\probe_test\stage12-upgrade\final'
before = json.load(open(os.path.join(OUT,'before.json'), encoding='utf-8'))
after = json.load(open(os.path.join(OUT,'after.json'), encoding='utf-8'))
T = r'D:\DroidExtend'
unins = open(os.path.join(T,'unins000.dat'),'rb').read()
text = unins.decode('utf-16le','ignore')
# count patterns
pats = {
  'star_wildcard': r'D:\\DroidExtend\\\*',
  '_internal': r'_internal',
  'localappdata': r'LocalAppData',
  'cursor-profile': r'cursor-profile',
  'settings.json': r'settings\.json',
  'DroidExtend.log': r'DroidExtend\.log',
  'updates': r'\\updates',
  'logs': r'\\logs',
  'diagnostics': r'diagnostics',
  'tmp': r'\\tmp',
}
counts = {}
for k,p in pats.items():
    counts[k] = len(re.findall(p, text, re.I))
analysis = {
  'before_files': len(before['files']), 'after_files': len(after['files']),
  'before_exe': [before['exe_size'], before['exe_sha256']],
  'after_exe': [after['exe_size'], after['exe_sha256']],
  'before_unins': [before['unins_dat_size'], before['unins_dat_sha256']],
  'after_unins': [after['unins_dat_size'], after['unins_dat_sha256']],
  'settings_equal': before['settings'] == after['settings'],
  'internal_exists_after': os.path.isdir(os.path.join(T,'_internal')),
  'unins_patterns': counts,
  'after_reg': after['reg'],
}
json.dump(analysis, open(os.path.join(OUT,'upgrade-analysis.json'),'w',encoding='utf-8'), ensure_ascii=False, indent=2)
print(json.dumps(analysis, ensure_ascii=False, indent=2)[:3000])
