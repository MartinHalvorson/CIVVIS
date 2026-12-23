# camp.py: per game difficulty, in-turn Gold jumps and whether a hostile camp or a village tile vanished near one of our units that turn
import json,glob,collections,re
out=collections.defaultdict(collections.Counter)
for f in sorted(glob.glob('*/events.jsonl')):
    diff=None; prev=None; camps=set(); huts=set(); js=[]
    for l in open(f,errors='replace'):
        if diff is None:
            m=re.search(r'DIFFICULTY_[A-Z]+',l)
            if m: diff=m.group(0)[11:]
        if '"IMPROVEMENT_' in l and '"plots"' in l:
            try: e=json.loads(l)
            except Exception: continue
            for p in e.get('plots',[]):
                k=(p.get('x'),p.get('y')); im=p.get('im') or p.get('imp') or p.get('improvement') or ''
                (camps.add if 'BARB' in str(im) else camps.discard)(k); (huts.add if 'GOODY' in str(im) else huts.discard)(k)
            continue
        if '"kind": "state"' not in l and '"kind":"state"' not in l: continue
        try: e=json.loads(l)
        except Exception: continue
        if prev and prev['turn']==e['turn'] and e['turn']<100:
            g=round(e['gold']-prev['gold'],1); fa=round(e['faith']-prev['faith'],1)
            here={(u.get('x'),u.get('y')) for u in e.get('units',[])}
            tag=('C' if here&camps else '')+('H' if here&huts else '')
            if g>0.5: out[(diff,tag)][g]+=1
            if fa>0.5: out[(diff,tag)]['F%s'%fa]+=1
        prev=e
for k,c in sorted(out.items(),key=str): print(k,c.most_common(14))
