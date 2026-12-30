import collections as C,statistics as S
from replay import *
from read import hs
names={'guarded':None,'decision':None,'safe':None,'gold':'early-route-feeds-production','food':'trade-growth-to-district'}
def verify(log):
 with open(log)as f:
  r=next(json.loads(l)for l in f if l.startswith('{') and '"genome"'in l)
  assert r['kind']=='genome'
  return set(r['treatments'])
def departure(route,state):
 uid,x,y=route
 body=next((u for u in state['units']if u['id']==uid and u['kind']=='UNIT_TRADER'),None)
 if not body:return dict(uid=uid,x=x,y=y,absent=True)
 a,b=body['x'],body['y']
 city=next((z for z in state['cities']if z['x']==a and z['y']==b),None)
 obs=next((o for o in state.get('route_options',[])if (o['origin_x'],o['origin_y'],o['dest_x'],o['dest_y'])==(a,b,x,y)),None)
 m=next((q for q in hs if q['tag']==state['run'] and q['t']==state['turn'] and q['f']==state.get('frame',0) and q['uid']==uid),None)
 taken=m and [m['m']['dest_x'],m['m']['dest_y']]==[x,y]
 des=next((c for c in state['cities']if [c['x'],c['y']]==[x,y]),None)
 return dict(uid=uid,x=x,y=y,at=[a,b],city=city['name'] if city else None,home=bool(des),to=des['name'] if des else None,pop=city.get('pop')if city else None,housing=city.get('housing') if city else None,war=any(c['at_war']for c in state['rivals']),pay=obs['yields'] if obs else None,actual=bool(taken),verified=m['verified'] if taken else None,gone=m['gone']if taken else None)
def match(label,partial=False):
 stats=C.Counter()
 records=[];changed=[];examples=[]
 selected=cases if label in ('guarded','decision','safe') else [q for q in cases if q['label']in ('study','later','latest')]
 for q in selected:
  tag=q['tag']
  if partial and not (Path(label)/(tag+'.jsonl.gz')).exists():continue
  a,b=load('plain',q),load(label,q)
  x=verify(Path('plain')/(tag+'.log'));y=verify(Path(label)/(tag+'.log'))
  assert (x==y if label in ('guarded','decision','safe')else x==y|{names[label]} and names[label]not in y)
  assert len(a)==len(b)
  indices={}
  stats['games']+=1;stats['frames']+=len(a)
  different=False
  for u,v in zip(a,b):
   assert u[:3]==v[:3]
   old,new=routes(u),routes(v)
   stats['original_orders']+=len(old);stats['alternative_orders']+=len(new)
   if u!=v:
    stats['diff']+=1
    if not different:
     stats['changed']+=1;different=True
     if old!=new:stats['first_route']+=1
    if sorted(old)==sorted(new):stats['other_frame']+=1
    else:stats['route_frame']+=1
    indices[u[0]]=(old,new)
    changed.append([tag,*u[:3],old,new])
  if not indices:continue
  i=-1
  for l in gzip.open(q['file']):
   if b'"kind": "state"'not in l and b'"kind":"state"'not in l:continue
   i+=1
   if i not in indices:continue
   state=json.loads(l)
   assert state['run']==tag and state['turn']==a[i][1]
   before,after=indices.pop(i)
   for uid in sorted(set(k[0]for k in before+after)):
    o=next((r for r in before if r[0]==uid),None);p=next((r for r in after if r[0]==uid),None)
    if o==p:continue
    row=dict(tag=tag,lane=q['lane'],idx=i,t=state['turn'],f=state.get('frame',0))
    for key,z in [('baseline',o),('candidate',p)]:
     row[key]=departure(z,state)if z else None
    records.append(row)
   if not indices:break
  assert not indices
 print(label,dict(stats),len(records))
 print(C.Counter((bool(r['baseline']),bool(r['candidate']))for r in records))
 if label in ('guarded','decision','safe'):
  for r in records[:25]:
   def show(z):return (z['city'],z['to'] or (z['x'],z['y']),z['gone'],(z['pay']['food'],z['pay']['production'])if z['pay']else None)if z else '-'
   print(r['tag'][-15:],r['t'],r['f'],show(r['baseline']),show(r['candidate']))
 else:
  rs=[r for r in records if all(r[k]and r[k].get('pay')for k in ('baseline','candidate'))]
  print('comparable',len(rs))
  for k in ('baseline','candidate'):
   print(k,sum(r[k]['home']for r in rs),{y:sum(r[k]['pay'][y]for r in rs) for y in ('food','production','gold','faith','science','culture')})
 data=dict(summary=stats,records=records,changed=changed)
 if not partial:Path(label+'-comparison.json').write_text(json.dumps(data,indent=1))
if __name__=='__main__':
 for lab in sys.argv[1:]:
  if lab in names:match(lab,'partial'in sys.argv)
