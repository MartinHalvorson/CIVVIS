from boards import *
from native_city_route_replay import FrameBoundary
def frames(rec):
 with fetch(rec) as f:
  b=FrameBoundary()
  prev=-1;seen=Counter()
  civ=None
  for i,line in enumerate(f,1):
   x=json.loads(line)
   if isinstance(x,dict):
    if x.get('kind')=='state'and not civ:civ=x.get('civ')
    key=b.observe(x)
    if key:
     assert key[0]>=prev
     prev=key[0];seen[key]+=1
  b.finish()
 print(rec['lane'],rec['idx'],len(seen),len(set(p[0]for p in seen)),max(seen.values()),min(seen),max(seen),civ,flush=True)
if __name__=='__main__':
 for r in json.loads((d/'board-selection.json').read_bytes()):
  if r['idx']<=4:
   try:frames(r)
   except Exception as e:print(r['lane'],r['idx'],str(e)[:166],flush=True)
