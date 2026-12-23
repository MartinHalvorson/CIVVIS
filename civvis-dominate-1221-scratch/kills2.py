# kills2.py: Faith paid for one kill between two frames, against 50% of the dead unit's Combat Strength, halved for Online
import json,glob,collections
U=json.load(open('/Users/civvis/CIVVIS/data/units.json')); out=collections.defaultdict(collections.Counter); res=collections.Counter()
for f in sorted(glob.glob('*/events.jsonl')):
    prev=None; dead=[]
    for l in open(f,errors='replace'):
        if '"kind": "combat"' in l:
            try: e=json.loads(l)
            except Exception: continue
            if e.get('defender_killed') and e.get('ours') and e.get('attacker',{}).get('player')==0: dead.append(e['defender'].get('kind','UNIT_?')[5:].lower())
            continue
        if '"kind": "state"' not in l: continue
        try: e=json.loads(l)
        except Exception: continue
        if e.get('kind')!='state': continue
        if prev and prev['turn']==e['turn']:
            fa=round(e['faith']-prev['faith'],2)
            if fa>0 and len(dead)==1 and dead[0] in U: out[(dead[0],U[dead[0]].get('strength'))][fa]+=1
            for r,v in (e.get('strategic_resources') or {}).items():
                a=(prev.get('strategic_resources') or {}).get(r)
                x=v if isinstance(v,(int,float)) else (v or {}).get('amount'); y=a if isinstance(a,(int,float)) else (a or {}).get('amount') if a else None
                if x is not None and y is not None and x>y and e['turn']<80: res[(r[9:],round(x-y,1))]+=1
        prev=e; dead=[]
for (k,s),c in sorted(out.items(),key=lambda x:-sum(x[1].values())): print(f"{k:22} {s} x.25={s*.25:.2f}",c.most_common(4))
print(res.most_common(14))
