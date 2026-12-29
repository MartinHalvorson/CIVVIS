"""Validate the actual Trader action sequence. One route from a city cannot prove two Traders took it."""
import json,collections as C,sys
from pairs import LAB,digest
def read(p):return json.loads(p.read_text())
for shape in sys.argv[1:]:
 d=LAB/'prototypes'/('transfer-'+shape)
 z=read(d/'route-actions.json');k=read(d/'transfer-check.json')
 assert len(z['cases'])==k['n']
 if (d/'observed.json').is_file():
  base=read(d/'observed.json')
  assert len(z['cases'])==len(base['cases'])
  for w,r in zip(z['cases'],base['cases'],strict=True):
   assert w['move']==r['move']and w['seed']==r['seed']
   assert [{k:v for k,v in o.items()if k!='orders'}for o in w['frames']]==r['frames']
 seqs=C.Counter();assign=[];ids=set()
 for q in z['cases']:
  m=q['move'];events=q['sequence']
  assert len(events)>=1 and events[0][2:]==['move',m['dest']]
  send=next((a for a in events if a[2]=='sent'),None)
  assert all((q['seed'],ev[1])not in ids for ev in events)
  ids.update((q['seed'],ev[1])for ev in events)
  if send:
   assert send[1]>events[0][1]
   b=next(x for x in q['frames']if x['t']==m['t']+send[0])
   new=next((r for r in b['active']if r[0]==m['dest']and r[1]==send[3]and r not in q['frames'][0]['active']),None)
   status='intended'if send[3]==m['origin']else 'redirected'
   if not new:status+=' unobserved'
   seqs[(status,send[0])]+=1
  else:status='no start';seqs[(status,None)]+=1
  assign.append(dict(seed=q['seed'],turn=m['t'],uid=m['unit'],initial=m['origin'],shift_to=m['dest'],start=events[0][1],result=status,sent=send))
 assert sum(seqs.values())==k['n']
 dist=C.Counter((q['seed'],q['turn'],q['initial'],q['shift_to'])for q in assign)
 print(shape,len(z['jobs']), 'games',len(assign),'attempts',len(dist),'distinct',seqs)
 for q in assign:
  if q['result']!='intended':print(q)
 (d/'verified-moves.json').write_text(json.dumps(assign,indent=1)+'\n')
