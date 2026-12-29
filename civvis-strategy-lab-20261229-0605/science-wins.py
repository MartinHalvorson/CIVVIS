"""Four different outcomes without a bonus. Compare both trajectories and the hidden race after the games."""
from pairs import LAB,digest
import collections as C,statistics as S,json,sys
from pathlib import Path
def read(p):return json.loads(p.read_text())
def table(n):
 doc=read(LAB/f'{n}.paired.json');m=read(LAB/n/'manifest.json');key='outgunned-seat-opens-armed'
 def gather(p):
  assert doc['hashes'][Path(p).name]==digest(p)
  seats={};rivals=C.defaultdict(list)
  for q in map(json.loads,open(p)):
   if q['kind'] not in ('game','rival'):continue
   s=q['seed'];q['trace']={v['turn']:v for v in q['trace']}
   if q['kind']=='game':seats[s]=q
   else:rivals[s].append(q)
  return {seed:marks(r,rivals[seed])for seed,r in seats.items()}
 v={}
 for b in m['confirm_runs']:
  p=b['baseline_jsonl'];q=next(x['jsonl']for x in b['arms']if x['tag']==key)
  a,c=gather(p),gather(q);assert set(a)==set(c)
  for s,x in a.items():
   assert s not in v and (x['civ'],x['seat'])==(c[s]['civ'],c[s]['seat'])
   v[s]=[x,c[s]]
 return v
def marks(r,others):
 assert r['player_target']=='science'and len({r['seat']}|{o['seat']for o in others})==6
 m={k:r[k]for k in ('seed','seat','civ','victory','winner','win','turn','cities_lost_100','cities_taken_100')}
 m['us']=r.get('project_turns',{})
 m['first']={k:min((o.get('project_turns',{}).get(k)for o in others if o.get('project_turns',{}).get(k)),default=None)for k in ('launch_earth_satellite','exoplanet_expedition')}
 m['snap']={}
 for t in [30,40,60,80,100,120,140,160]:
  if t not in r['trace']:continue
  q=r['trace'][t]
  a={k:q[k]for k in ('cities','population','techs','science','military','production','culture','trade_routes')}
  options=[o['trace'][t]for o in others if t in o['trace']]
  a['gap']=max(o['techs']for o in options)-q['techs'] if options else None
  m['snap'][t]=a
 return m
def pp(x):return [round(u,1)if type(u)==float else u for u in x]
for label in sys.argv[1:]:
 v=table(label);(LAB/f'{label}-race.json').write_text(json.dumps(v,indent=1)+'\n')
 for i in [0,1]:
  rows=[q[i]for q in v.values()];g=[q for q in rows if 100 in q['snap'] and q['snap'][100]['cities']>=10]
  print(label,i,len(rows),'of which 10+',len(g),'sats',sum('launch_earth_satellite'in q['us']for q in rows),'10+',sum('launch_earth_satellite'in q['us']for q in g),'wins',sum(x['win']for x in rows),'among10+',sum(x['win']for x in g))
 for s in sorted(v):
  a,b=v[s]
  if a['win']==b['win']:continue
  if label=='armed-science':continue
  print(s,a['civ'])
  for q in [a,b]:
   print(' ',q['win'],q['victory'],q['turn'],'cities30/60/100',*[q['snap'][t]['cities']for t in [30,60,100]],'gap60/100',*[q['snap'][t]['gap']for t in [60,100]],'P/S/R100',pp(q['snap'][100][k]for k in ['production','science','trade_routes']),'sat,ex,first rival',*[q['us'].get(k)for k in q['first']],*q['first'].values())
