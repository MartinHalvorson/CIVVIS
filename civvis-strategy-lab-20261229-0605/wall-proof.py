"""Known enemies, order targets, and subsequent observed control. No projection of the host outcome."""
from pairs import LAB,digest
from pathlib import Path
import json,gzip
from repairs_native import dis,xy
def read(p):return json.loads(p.read_text())
d=LAB/'history-replay';folder=d/'wall';res=read(folder/'comparison.json');assert (res['games'],res['frames'],len(res['diffs']))==(40,14404,2)
forces=[];total=0
for p in folder.glob('*Z-0.json'):
 a=read(p);b=read(folder/p.name.replace('-0.json','-1.json'));assert a['inputs']['forces']==b['inputs']['forces']
 for mode,j in enumerate([a,b]):
  binary=(Path.cwd() if mode else LAB/'wall-pre')/'target/ci/civvis_orders'
  assert j['inputs']['exe']==digest(binary)
  total+=len(j['game']['decisions'])
 forces.append(set(a['inputs']['forces']))
assert len(forces)==40 and total==2*res['frames']
print('explicit force lists',[(n,sum(n in s for s in forces))for n in ('stacked-shooter-steps-out','battle-planner-3','battle-planner-2')])
for r in res['diffs']:
 game=r['tag'];first=read(folder/(game+'-0.json'));file=d/(first['game']['lane']+'--'+game+'.gz')
 assert digest(file)==first['inputs']['sha256']
 tr=[read(folder/(game+'-trace'+str(k)+'.json'))for k in range(2)]
 for z in tr:
  assert all(t in z['genome']['treatments']for t in ['stacked-shooter-steps-out','battle-planner-3'])
  assert any('stacked-shooter-steps-out:'in v for v in z['traces'][0]['why'])
 name='Lixus' if r['turn']==74 else 'Ziz';t=r['turn'];boards=[];width=74;events=[]
 with gzip.open(file)as f:
  for raw in f:
   j=json.loads(raw)
   if j.get('kind')=='tiles':width=j.get('width',width)
   if 'turn' not in j or j['turn']<t:continue
   if j['turn']>t+10:break
   if j['kind']=='state':boards.append(j)
   if j.get('kind')=='order_verified' and j['turn']==t:events.append(j)
 b=boards[0];c=next(c for c in b['cities']if c['name']==name);at=xy(c)
 def unitorder(arm,uid,verb='MOVE_TO'):
  return [(int(u[3]),int(u[4]))for u in r[arm]if u[0]=='unit'and u[1]==verb and u[2]==str(uid)]
 rifle,= [q for q in b['units'] if xy(q)==at and q.get('ranged',0)>0 and unitorder('new',q['id'])]
 land,=[q for q in b['units']if xy(q)==at and q.get('combat',0)>0 and not q.get('ranged',0) and unitorder('old',q['id'])]
 assert not unitorder('new',land['id'])and not unitorder('old',rifle['id'])
 to,=unitorder('new',rifle['id']);assert 1<=dis(at,to,width)<=2
 tile=next(q for _,q in tr[1]['traces'][0]['tiles'] if xy(q)==to)
 hostile={p['player'] for p in b['rivals'] if p.get('at_war')};enemies=[u for u in b.get('hostiles',[]) if u.get('player')in hostile]+[u for p in b['rivals']if p['player']in hostile for u in p.get('units',[])]
 near=sorted(set((dis(to,xy(u),width),u['kind'],xy(u))for u in enemies if u.get('combat',0)>0 and not u.get('ranged',0)))
 oc=[u['kind'] for u in b['units'] if xy(u)==to]
 states=[]
 for step in boards:
  city=next((v for v in step['cities']if v['id']==c['id']),None)
  if not city:states.append((step['turn'],None,None));break
  states.append((step['turn'],step['frame'],city['defense']))
 print(game,name,c['max_damage']-c['damage'],c['max_wall_damage']-c['wall_damage'],at,land['kind'],land['combat'],rifle['kind'],rifle['combat'],'to',to,tile.get('t'),tile.get('vis'),oc,'nearest',near[:2],'shot',unitorder('new',rifle['id'],'RANGE_ATTACK'),'original',states[:5],states[-1])
 print('forecast only',sorted(set((dis(to,xy(u),width),u['kind'],u.get('ranged',0),u.get('combat',0)) for u in enemies if u.get('combat',0)>0 and dis(to,xy(u),width)<=3)))
 print('host',[(e['subject'],e['verb'],e['checked_on'])for e in events if e.get('subject')in [land['id'],rifle['id']]])
