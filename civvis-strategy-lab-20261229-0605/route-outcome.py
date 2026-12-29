"""Observe the transfer and the appearance of a new route with the intended endpoints after it."""
from collections import Counter
import json,sys
from route_source import LAB,play,read,digest
for shape in sys.argv[1:]:
 name='transfer-'+shape;d=LAB/'prototypes'/name
 meta=read(d/'manifest.json');report=read(d/'transfer-check.json')
 jobs=sorted({q['seed']for q in report['moves']});cases=[]
 for seed in jobs:
  boards=play(name,'test',seed)
  for q in report['moves']:
   if q['seed']!=seed:continue
   m=q['move'];t=m['t'];uid=m['unit'];dest=m['origin'];origin=m['dest'];frames=[];assigned=None;found=None
   for u in range(t,min(t+11,max(boards)+1)):
    if u not in boards:break
    snap=boards[u];assert snap['seed']==seed
    z=next((v for v in snap['traders'] if v[0]==uid),None)
    where=next((c[0]for c in snap['cities']if z and c[1]==z[1]),None)
    routes=snap['active'];match=next((r for r in routes if r[:2]==[origin,dest]),None)
    if u>t and match and match not in boards[t]['active'] and found is None:found=u-t
    if u>t and where==origin and assigned is None:assigned=u-t
    frames.append(dict(t=u,at=where,unassigned=bool(z),route=match,active=routes,orders=snap["orders"]))
   assert frames and frames[0]['t']==t
   sequence=[(x['t']-t,idx,op,city) for x in frames for idx,op,unit,city in x["orders"] if unit==uid]
   print("verified actions",sequence)
   print(seed,t,uid,dest,'to',origin,'at new city',assigned,'route first read',found,'uid follow-up',q['result'],flush=True)
   cases.append(dict(**q,sequence=sequence,first_seen=found,at_new_city=assigned,frames=frames))
 assert len(cases)==report['n']
 (d/'route-actions.json').write_text(json.dumps(dict(jobs=jobs,cases=cases),indent=1)+'\n')
 print(name,len(jobs),'reproduced games,',len(cases),'moves, first observation of intended route:',Counter(v['first_seen']for v in cases),'at origin:',Counter(v['at_new_city']for v in cases))
