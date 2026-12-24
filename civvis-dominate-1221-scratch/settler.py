# settler.py RUNDIR SEAT UNITID: where a Settler stood turn by turn, its orders, and what became of them
import json,glob,sys,collections
R,p,u=sys.argv[1],sys.argv[2],int(sys.argv[3])
ev=glob.glob(R+'/*-p%s/events.jsonl'%p)[0]; pos=[]; cities=[]; kinds=collections.Counter(); oth=[]
for l in open(ev,errors='ignore'):
    if '"kind":"state"' in l:
        s=json.loads(l,strict=False)
        if s.get('frame'): continue
        n=len(s['cities'])
        if not cities or cities[-1][1]!=n: cities.append((s['turn'],n))
        for x in s.get('units',[]):
            if x.get('id')==u: pos.append((s['turn'],x['x'],x['y'],x.get('moves')))
    elif str(u) in l:
        try: e=json.loads(l,strict=False)
        except: continue
        kinds[(e.get('kind'),e.get('op') or e.get('reason') or e.get('why') or '')]+=1
        if len(oth)<400: oth.append((e.get('turn'),e.get('kind'),{k:v for k,v in e.items() if k not in('kind','turn','ts','unit','seat')}))
print('cities',cities); print('positions',[(t,x,y) for t,x,y,m in pos]); print(kinds.most_common(20))
for o in oth[:14]: print(str(o)[:260])
