"""Read host-visible upgrade quotes and verified receipts. One first frame per turn."""
from pathlib import Path
from pairs import LAB
from repairs_native import dis,xy
from live_status import tree_blobs
import io,gzip,json,collections as C,sys,re
ref=(LAB/'start-revisions.txt').read_text().splitlines()[1]
rules=json.load(open('data/units.json'))
root=LAB/'post-upgrades';root.mkdir(exist_ok=True)
def read(p):return json.loads(p.read_text())
games={x['game']['row']['tag']:x['game']['row']['target'] for x in read(LAB/'cohort.json') if (LAB/'turns'/(x['game']['row']['tag']+'.json')).exists()}
pasts=read(LAB/'city-drops.json')
def unitspec(u):
 k=u.removeprefix('UNIT_').lower()
 if k in rules:return rules[k]
 alt=rules.get(k.partition('_')[-1],{})
 return alt if alt.get('unique_to') else {}
def run(tag,lines):
 w=74;seen=set();hist=[];attempts=set();fail=set();verified=set();num=0;notes=C.Counter();missing=C.Counter();avail=0
 for line in lines:
  if b'"kind": "tiles"' in line or b'"kind":"tiles"' in line:
   if not seen:w=json.loads(line).get('width',w)
   continue
  if b'"kind": "state"' not in line and b'"kind":"state"' not in line:
   if b'"UPGRADE"' in line:
    e=json.loads(line)
    if e.get('verb')=='UPGRADE':
     x=e['turn'],e.get('subject')
     if e['kind']=='order_verified':verified.add(x)
     if e['kind']=='order_failed':fail.add(x)
   continue
  v=json.loads(line);t=v['turn']
  if t in seen or v.get('terminal_snapshot'):continue
  seen.add(t);num+=1
  if any(u.get('upgrade_to') for u in v['units']):avail+=1
  sites={xy(c):c for c in v['cities']}
  atwar={p['player'] for p in v.get('rivals',[]) if p.get('at_war')}
  enemies=[u for u in v.get('hostiles',[]) if u.get('player') in atwar]+[dict(u,player=p['player']) for p in v.get('rivals',[]) if p['player'] in atwar for u in p.get('units',[])]
  for u in v['units']:
   if not u.get('upgrade_to') or u.get('combat',0)<=0 or u.get('embarked') or xy(u) not in sites: continue
   a=unitspec(u['kind']);b=unitspec(u['upgrade_to'])
   if a.get('domain','land')!='land' or b.get('domain','land')!='land':continue
   if not b.get('strength') or not a.get('strength'):
    missing[(u['kind'],u['upgrade_to'])]+=1;continue
   if b['strength']-a['strength']<5:continue
   at=xy(u);city=sites[at];opts=sorted(set((h['player'],h['kind'],xy(h),h.get('combat',0)) for h in enemies if (h.get('combat',0)>0 or h.get('ranged',0)>0) and dis(at,xy(h),w)<=2))
   if not opts:continue
   loss=next((x['next'] for x in pasts if x['tag']==tag and tuple(x['pos'])==at and 1<=x['next']-t<=7),None)
   hist.append(dict(tag=tag,lane=games[tag],turn=t,name=city['name'],at=at,uid=u['id'],kind=u['kind'],to=u['upgrade_to'],reason=u.get('upgrade_blocked_reason'),cost=u.get('upgrade_cost'),moves=u.get('moves'),gold=v.get('gold'),hp=u.get('hp'),damage=city['damage'],walls=city['max_wall_damage']-city['wall_damage'],defense=city['defense'],gain=b['strength']-a['strength'],enemies=opts,loss=loss))
 for r in hist:
  k=r['turn'],r['uid']
  r.update(verified=k in verified,failed=k in fail,totalverified=sum(a==r['turn'] for a,b in verified))
 result=dict(tag=tag,turns=num,with_offer=avail,verified=len(verified),failures=len(fail),skip=[(*k,v) for k,v in missing.items()],posts=hist)
 (root/(tag+'.json')).write_text(json.dumps(result,indent=1))
def summarize():
 a=[read(f) for f in root.glob('*.json')];posts=[r for d in a for r in d['posts']]
 print('games',len(a),'games with offers',sum(bool(v['with_offer']) for v in a),'receipts',sum(v['verified'] for v in a),'unknown specs',sum(len(v['skip']) for v in a))
 print('posts',len(posts),'reasons',C.Counter((r['reason'] or 'free')[:14] for r in posts))
 for subset in [posts,[r for r in posts if r['loss']]]:
  free=[r for r in subset if not r['reason'] and r['cost']!=None]
  print('n',len(subset),'open',len(free),'games',len(set(r['tag'] for r in free)),'verified',sum(r['verified'] for r in free),'failed',sum(r['failed'] for r in free),'other',sum(not r['verified'] and r['totalverified']>0 for r in free))
  for r in [r for r in free if not r['verified'] and not r['totalverified']][:4]:
   print(r['tag'],r['name'],r['turn'],r['kind'],r['to'],r['cost'],int(r['gold']),r['loss'])
if __name__=='__main__':
 todo=[k for k in games if not (root/(k+'.json')).exists()];missing=[]
 for k in todo:
  if len(sys.argv)>1 and sys.argv[1] not in k:continue
  p=next((p for p in (LAB/'history-replay').glob('*--'+k+'.gz')),None)
  if p:
   with gzip.open(p) as f:run(k,f)
  else:missing.append('runs/'+k+'/events.jsonl.gz')
 if missing:
  for name,b in tree_blobs(Path.cwd(),ref,missing):
   with gzip.GzipFile(fileobj=io.BytesIO(b)) as f:run(name.split('/')[1],f)
 summarize()
