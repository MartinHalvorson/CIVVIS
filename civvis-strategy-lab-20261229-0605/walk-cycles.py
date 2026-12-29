from pathlib import Path
import json,os,collections as C
l=Path(os.environ['LAB'])
cases=[]
for p in sorted((l/'repair-audit').glob('*.json')):
 d=json.load(p.open());f={r['turn']:r for r in d['frames']};c=C.Counter();done=set()
 for t,r in f.items():
  for u,v in r['builders'].items():
   if (u,t) in done:continue
   group=[v];cur=t
   while cur+1 in f:
    z=f[cur+1]['builders'].get(u)
    if not z or z[1]!=v[1] or z[0]==group[-1][0] or len(group)>1 and group[-2][0]!=z[0]:break
    group.append(z);cur+=1
   if len(group)<4:continue
   done.update((u,i) for i in range(t,cur))
   core=[s for s in range(t,cur+1) if any(u in q[-1] for q in f[s]['eligible'])]
   record=dict(tag=d['tag'],start=t,end=cur,turns=cur-t+1,uid=int(u),charges=v[1],a=v[0],b=group[1][0],ready=[k[2] for k in group],near=core)
   cases.append(record)
(l/'cycles.json').write_text(json.dumps(cases,indent=1)+'\n')
print(len(cases),len(set((x['tag'],x['uid']) for x in cases)),'distinct')
for x in cases: print(x['tag'][-10:],x['start'],x['end'],x['uid'],x['charges'],x['a'],x['b'],len(x['near']))
