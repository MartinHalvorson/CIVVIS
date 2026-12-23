# kills3.py: for single kills with a Faith jump, the host's own preview strength beside what was paid
import json,glob
for f in sorted(glob.glob('*/events.jsonl')):
    prev=None; dead=[]; units={}
    for l in open(f,errors='replace'):
        if '"kind": "combat"' in l:
            try: e=json.loads(l)
            except Exception: continue
            if e.get('defender_killed') and e.get('ours'): dead.append(e)
            continue
        if '"kind": "state"' not in l: continue
        try: e=json.loads(l)
        except Exception: continue
        if e.get('kind')!='state': continue
        if prev and prev['turn']==e['turn']:
            fa=round(e['faith']-prev['faith'],2)
            if fa>0 and len(dead)==1:
                d=dead[0]; p=d.get('preview') or {}; k=d['defender'].get('kind','?')[5:]
                h=[x for x in (prev.get('hostiles') or []) if x.get('id')==d['defender'].get('id')]
                print(f"{k:22} paid {fa:4} x4={fa*4:5} preview {p.get('defender_strength')} mod {p.get('defender_strength_modifier')} total {p.get('defender_total_strength')} | "+(json.dumps({a:b for a,b in h[0].items() if a in('formation','military_formation','combat','strength','ranged','kind','army','corps')}) if h else '-'))
        prev=e; dead=[]
