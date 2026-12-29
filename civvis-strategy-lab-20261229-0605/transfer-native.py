"""Replay the shift-to-Magnus pilot against identical host prefixes. Keep trips and offers separate."""
from pairs import LAB,digest
from live_decisions import live_genes,replay
from pathlib import Path
import collections as C,json,gzip,sys
def read(p):return json.loads(p.read_text())
def diff(x,y):return list((C.Counter(map(tuple,x))-C.Counter(map(tuple,y))).elements())
def xy(q):return q['x'],q['y']
def frm(q):return q['origin_x'],q['origin_y']
def to(q):return (q['dest_x'],q['dest_y']) if 'dest_x' in q else (q['destination_x'],q['destination_y'])
def offer(board,fr,dest):
 return next((o for o in board.get('route_options',[])if frm(o)==fr and to(o)==dest),None)
def prefix(p):
 with gzip.open(p) as f:
  for line in f:
   if b'"kind":"state"' not in line and b'"kind": "state"'not in line:continue
   u=json.loads(line)
   if u['turn']>101:break
   yield u
def strict(x,y):
 return all(9*y[a]>=10*x[a]for a in ['production','culture','faith','gold','science']) and 9*y['food']>10*x['food']
folder=LAB/'prototypes'/'native-transfer';folder.mkdir(exist_ok=True,parents=True)
binary=[LAB/'tested-bins/guard-base/civvis_orders',LAB/'magnus-probe/target/ci/civvis_orders']
arms=[digest(z) for z in binary];assert arms[0]!=arms[1]
match=[a for h in ['study','holdout']for a in read(LAB/f'magnus-routes-{h}.json')]
def run(k,r,i):
 label=r['label'];lane=r['lane'];src=Path(r['file']);assert digest(src)==r['source']
 active=sorted(live_genes(lane));e={}
 for arm in [i%2,1-i%2]:
  p=folder/f'{k}-{arm}.json'
  ref=dict(source=r['source'],flags=active,binary=arms[arm],archive=k)
  if not p.exists():
   result=replay(binary[arm],src,last_turn=100)
   assert result['game']==k and result['lane']==lane and not result['trouble'],result['trouble']
   p.write_text(json.dumps(dict(ref=ref,result=result))+'\n')
  q=read(p);assert q['ref']==ref
  e[arm]=q['result']['decisions']
 z=dict(game=k,group=label,lane=lane,frames=len(e[0]),changed=0,routes=0,transfers=0,records=[],other=[])
 events=[];prior={}
 for n,(a,b) in enumerate(zip(e[0],e[1],strict=True)):
  assert a[:2]==b[:2];t,f=a[:2]
  for w in a[-1]:
   if w[:2]==['unit','TRADE_ROUTE']:z['routes']+=1
   if w[:2]==['unit','TELEPORT_TO_CITY']:z['transfers']+=1
  if a==b:continue
  z['changed']+=1
  u=diff(a[-1],b[-1]);v=diff(b[-1],a[-1])
  for item in v:
   cur=next((o for o in u if o[0:2]==('unit','TRADE_ROUTE') and o[2]==item[2]),None)
   if item[0:2]!=('unit','TELEPORT_TO_CITY')or not cur:continue
   events.append((n,t,f,int(item[2]),tuple(map(int,cur[3:])),tuple(map(int,item[3:]))))
   u.remove(cur)
  v=[o for o in v if o[:2]!=('unit','TELEPORT_TO_CITY')or not any(event[0]==n and str(event[3])==o[2] for event in events)]
  if u or v:z['other'].append([t,f,u,v])
 by_n=C.defaultdict(list)
 for ev in events:by_n[ev[0]].append(ev)
 if by_n:
  for idx,board in enumerate(prefix(src)):
   t=board['turn'];f=board.get('frame',0)or 0
   for row in z['records']:
    fr=tuple(row['proposal_xy']);home=tuple(row['home_xy'])
    if t!=row['t']+1 or 'still_quoted'in row:continue
    option=offer(board,fr,home)
    row['still_quoted']=option is not None
    row['still_good']=bool(option and strict(row['original'],option['yields']))
    row['next_quote']=option and option['yields']
   for _,s,g,uid,before,after in by_n[idx]:
    assert (s,g)==(t,f)
    trader,=[u for u in board['units'] if u['kind']=='UNIT_TRADER' and u['id']==uid];home=xy(trader);c={xy(d):d for d in board['cities']}
    start,proposed=offer(board,home,before),offer(board,after,home)
    assert trader['moves']>0 and start and proposed and start['dest_player']==proposed['dest_player']==0
    old=start['yields'];new=proposed['yields'];assert strict(old,new)
    governor=next(u for u in board['governors']if u['type']=='GOVERNOR_THE_RESOURCE_MANAGER')
    ok=governor['established']and not governor.get('neutralized_turns')and xy(governor)==home and 'GOVERNOR_PROMOTION_RESOURCE_MANAGER_SURPLUS_LOGISTICS'in governor['promotions']
    assert ok
    pc=c[after];city=c[home]
    historical=next((a for a in match if a['game']==k and a['turn']==s and (a['frame']or 0)==g and a['trader']==uid and to(a['quote'])==before),None)
    alt=next((q for q in historical['alternatives'] if tuple(q['at'])==after),None) if historical else None
    details=dict(t=s,f=g,trader=uid,home=city['name'],build=city.get('producing'),population=city['pop'],home_xy=home,original_to=c[before]['name'],original=old,proposal=pc['name'],proposal_xy=after,size=pc['pop'],housing=pc['housing'],amenities=pc['amenities']-pc['amenities_needed'],new=new,visible_war=any(u.get('at_war')for u in board.get('rivals',[])),historical=bool(historical),screen=alt and alt['strict'],exceptions=alt and alt['skip'])
    z['records'].append(details)
 assert len(z['records'])==len(events)
 return z
cases=read(LAB/'plots-logs/cases.json')
group=sys.argv[1];rows=[]
for i,(k,r) in enumerate(cases.items()):
 if (group=='science')!=(r['lane']=='science'):continue
 q=run(k,r,i);rows.append(q)
 (folder/f'{group}.json').write_text(json.dumps(rows,indent=1)+'\n')
 print(group,len(rows),q['group'],q['lane'],k,q['frames'],q['changed'],len(q['records']),len(q['other']),flush=True)
for label in ['study','holdout']:
 z=[r for r in rows if r['group']==label];allr=[a for r in z for a in r['records']]
 print(label,len(z),sum(r['frames']for r in z),sum(r['routes']for r in z),sum(r['transfers']for r in z),len(allr),sum(bool(r['records'])for r in z),len({(r['game'],a['t'],a['trader'])for r in z for a in r['records']}),C.Counter((a['historical'],a.get('still_good'),a.get('screen'))for a in allr))
