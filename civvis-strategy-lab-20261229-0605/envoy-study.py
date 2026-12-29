"""Use only the known minor roster on each board and the seat's own envoys."""
from pairs import LAB,digest
from pathlib import Path
import json,gzip,collections as C,sys,statistics as S
def read(p):return json.loads(p.read_text())
city={r['name'].lower():r['type']for r in read(LAB/'current-scout/data/city_states.json')['roster']}
lookup={'ANTIOCH':'Venice','BABYLON':'Anshan','JAKARTA':'Bandar Brunei','LISBON':'Mogadishu','MOHENJO_DARO':'Mohenjo-Daro','PALENQUE':'Mitla'}
def minor(m):
 uid=m['civ'].removeprefix('CIVILIZATION_');n=lookup.get(uid,uid.replace('_',' ').title());k=city.get(n.lower())
 if k is None:
  n=next((c['name']for c in m.get('cities',[])if c['name'].lower() in city),n)
  k=city.get(n.lower())
 return [n,k,m['envoys'],m.get('can_send_envoy',False)and not m.get('at_war',False),m.get('suzerain')]
def run(v):
 f=Path(v['file']);assert digest(f)==v['source']
 steps={};placed=[]
 with gzip.open(f)as q:
  for line in q:
   if b'"state"'not in line and b'"order_verified"'not in line:continue
   a=json.loads(line);t=a.get('turn')or 0
   if t>126:break
   if a['kind']=='order_verified' and a['order_kind']=='envoy':
    placed.append((t,a['subject'],a.get('checked_on')));continue
   if a['kind']!='state' or t in steps:continue
   c=a['cities'];mm=a.get('minors',[]);bb=C.Counter(x for y in c for x in y.get('buildings',[]))
   steps[t]=dict(minors={int(m['player']):minor(m)for m in mm},free=a.get('envoys_free',0),lib=bb['BUILDING_LIBRARY'],uni=bb['BUILDING_UNIVERSITY'],lab=bb['BUILDING_RESEARCH_LAB'],cities=len(c))
 data=[]
 for t,r in steps.items():
  ids=[m for m,(name,k,n,ok,suz) in r['minors'].items()if k=='scientific'and ok]
  canpay=[]
  for m in ids:
   n=r['minors'][m][2]
   for tier,fee in [('lib',1),('uni',3),('lab',6)]:
    if r[tier]and n<fee<=n+r['free']:canpay.append([m,tier,fee-n,r[tier]])
  grants=[]
  for ti,m,h in placed:
   if ti!=t:continue
   before=r['minors'].get(m);after=steps.get(t+1,{}).get('minors',{}).get(m)
   grants.append(dict(pid=m,verified=h,pre=before,post=after,increased=bool(before and after and before[0]==after[0]and after[2]>before[2])))
  data.append(dict(t=t,**r,eligible=canpay,known=ids,most=max((r['minors'][m][2]for m in ids),default=-1),grants=grants))
 return dict(tag=v['tag'],lane=v['lane'],data=data,all_orders=placed)
def stats(z):
 for t in [60,100]:
  d=[p for g in z for p in g['data'] if p['t']==t and p['cities']]
  print(t,len(d),'Library, library + sendable, thresholds 1 3 6',*[sum(p['lib']>0 and p['most']>=m for p in d)for m in [-1,0,1,3,6]],'unknown',C.Counter(row[0] for p in d for row in p['minors'].values() if not row[1]))
 clean=[(g,p)for g in z for p in g['data']if p['t']<=125 and p['cities']]
 gr=[(g,p)for g,p in clean if p['grants']]
 qual=[(g,p)for g,p in gr if p['eligible'] and all(v['increased']for v in p['grants']) and p['free']>0]
 off=[(g,p)for g,p in qual if not any(v['pid'] in p['known'] for v in p['grants'])]
 print(len(z),'games',len(gr),'order turns',sum(len(p['grants'])for g,p in gr),'receipts',sum(v['increased']for g,p in gr for v in p['grants']),'followed by increases. tier choices',len(qual),'elsewhere',len(off),C.Counter(g['lane'] for g,p in off))
 print('free tokens cover tier on',sum(bool(p['eligible']) for g,p in clean),'of',len(clean),'turns')
 for g,p in off:
  if g['lane']=='science':print(g['tag'][-13:],p['t'],p['free'],[[p['minors'][str(m)][0],q,e,c]for m,q,e,c in p['eligible']],[(r['pre'][0],r['pre'][2],r['post'][2])for r in p['grants']])
for label in sys.argv[1:]:
 p=LAB/('envoy-'+label+'.json')
 if not p.exists():
  z=[run(v)for v in read(LAB/'plots-logs/cases.json').values()if v['label']==label]
  p.write_text(json.dumps(z)+'\n')
 z=read(p);print(label);stats(z);print('Science');stats([g for g in z if g['lane']=='science'])
