import json, sys, os
sys.path.insert(0, r'D:\probe_test\droid-extend-s8\tools\tmp\stage8-touch')
import e2e_stage8 as e
d = r'D:\probe_test\droid-extend-s8\tools\tmp\stage8-touch\evidence\new-apk-strict-pass'
rep = json.load(open(os.path.join(d, 'report.json'), encoding='utf-8'))
print('report keys:', list(rep.keys()))
recs = e.read_events(os.path.join(d, 'record.jsonl'))
gs = rep.get('gestures') or []
print('gestures:', [(g.get('name'), g.get('kind'), g.get('expected_tick'), g.get('expected_tick2')) for g in gs])
res = e.match_gesture_sequence(recs, gs)
print('reanalysis:', json.dumps(res, ensure_ascii=False))
out = {'note': 'offline re-analysis of saved record.jsonl with drag box margin 24 ticks (0.94px); device run unchanged', 'result': res}
json.dump(out, open(os.path.join(d, 'reanalysis_drag_margin24.json'), 'w', encoding='utf-8'), ensure_ascii=False, indent=1)