from pathlib import Path
import json,statistics as s,collections as C,sys,os
from pairs import LAB
def results(file='cash-80.json'):
 data=json.load((LAB/file).open())
 for r in data:
  for a in r['matched']:
   if not a['match']or a['observed']!=10 or a['t']>=75:continue
   tile=tuple(a['yields']or[0]*6)
   if len(tile)>6: print(tile)
   def val(p):
    return sum(x*y for x,y in zip(p,(2,2.2,.7,1.2,1.2,.4)))
   c=a['city'];old=[tuple(y[l] for l in ['food','production','gold','science','culture','faith']) for p,y in c['worked'] if p!=c['at']]
   plain=not a['resource'] and not any(tile[2:])
   major=[q for q in old if q[1]<=tile[1]-1]
   paid=[q for q in major if sum(tile[:2])>sum(q[:2])]
   diff=max((val(tile)-val(q)for q in paid),default=-100)
   ok=diff>=1-1e-9
   kind='special' if not plain else 'plain'+''.join(str(int(f)) for f in tile[:2])
   reason='strong' if ok else 'small' if paid else 'food' if major else 'prod'
   if c.get('housing',0)-c['pop']<1:reason='capped'
   yield dict(a,kind=kind,diff=diff,reason=reason,tag=r['tag'],lane=r['lane'],boost=r['boost'],old=old)
def stats(d):
 bad=[a for a in d if not a['worked']]
 return len(d),len(bad),sum(a['price']for a in bad),round(s.mean(len(a['worked']) for a in d),2),sum(a['district']for a in bad)
if __name__=='__main__':
 d=list(results(*(sys.argv[1:2])))
 for k in sorted(set((a['kind'],a['reason'])for a in d)):
  g=[a for a in d if(a['kind'],a['reason'])==k]
  print(*k,*stats(g))
 if '--detail'in sys.argv:
  for a in d:
   if a['kind']=='plain22'and a['reason']!='strong':
    print(a['tag'][-16:],a['t'],a['city']['name'],len(a['worked']),a['feature'],a['reason'],round(a['diff'],2),[''.join(map(str,g)).rstrip('0')for g in a['old']])
