from boards import *
from native_city_route_replay import FrameBoundary
from collections import deque
records=json.loads((d/'board-selection.json').read_bytes())
for rec in sorted((r for r in records if r['idx']<=4),key=lambda r:(r['idx']!=2,r['lane'])):
 b=FrameBoundary();prev=(0,-1); tail=deque(maxlen=8); q=0;high=True
 with fetch(rec)as f:
  for i,raw in enumerate(f,1):
   event=json.loads(raw)
   key=b.observe(event)
   if key:
    q+=1
    if key<=prev:high=False
    prev=key
   tail.append((event.get('kind'),event.get('turn'),event.get('frame')))
 print(rec['lane'],rec['idx'],q,high,prev,b.pending,list(tail)[-5:],flush=True)
