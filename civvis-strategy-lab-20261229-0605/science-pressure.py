"""Measure how much of the unassisted loss precedes the Spaceport. Descriptive only."""
from pairs import LAB,digest,load_rows
from pathlib import Path
import collections as C,statistics as S,json,sys
def read(p):return json.loads(p.read_text())
def mid(a):
 v=[q for q in a if q!=None];return None if not v else round(S.median(v),2)
def games(key,lab):
 d=LAB/f'{key}-{lab}'
 m=read(d/'manifest.json');tags=set((d/'genome.txt').read_text().split())
 for i in range(m['n']//16):
  p=d/f'base-{16*i:03d}.jsonl';assert digest(p)==p.with_suffix('.sha256').read_text().strip()
  seeds=range(m['start']+i,m['start']+m['n'],m['n']//16)
  h,rows=load_rows(p,tags,seeds);assert h.get('seat_cheat_level')==(2 if lab=='science' else None)
  rivals=C.defaultdict(list)
  for l in p.open():
   r=json.loads(l)
   if r['kind']!='rival':continue
   r['trace']={z['turn']:z for z in r['trace']};rivals[r['seed']].append(r)
  for s,x in rows.items():
   assert x['player_target']=='science'and len({r['seat']for r in rivals[s]}|{x['seat']})==6
   yield x,rivals[s]
def mark(r):return r.get('project_turns',{}).get('launch_earth_satellite')
def assess(rows):
 a=[x for x,rs in rows];n=len(a);b={'pairs':n,'won':sum(x['win']for x in a),'loss':C.Counter(x['victory'] for x in a if not x['win']),'city2':mid(x.get('city_two_turn')for x in a),'city3':mid(x.get('city_three_turn')for x in a),'end':mid(x['turn']for x in a),'held':sum(x.get('capital_held',0) for x in a),'ours':sum(bool(mark(x))for x in a),'ours_at':mid(mark(x)for x in a),'them':sum(any(mark(r)for r in rs)for _,rs in rows),'them_at':mid(min([mark(r)for r in rs if mark(r)],default=None) for _,rs in rows),'before':sum(mark(x)!=None and all(not mark(r) or mark(r)>mark(x) for r in rs)for x,rs in rows)}
 for t in [30,50,60,80,100,125,150]:
  full=[(x['trace'][t],[r['trace'][t]for r in rs])for x,rs in rows if t in x['trace'] and all(t in r['trace']for r in rs)]
  good=[(x,rs)for x,rs in full if x['alive']and x['cities']]
  if not good:continue
  v=dict(n=len(good),total=len(full))
  for f in ['cities','population','techs','culture','science','districts','production','military','trade_routes','fighters','units_lost','units_lost_to_majors']:
   g=[(x[f],max(r[f]for r in rs))for x,rs in good]
   v[f]=dict(us=mid(u for u,m in g),best=mid(m for u,m in g),gap=mid(u-m for u,m in g),front=sum(u>=m for u,m in g))
  b[t]=v
 return b
allout={}
for lab in ['unassisted','science']:
 allrows=[]
 for base in ['mach','repair','guard']:
  z=list(games(base,lab));b=assess(z);allrows.extend(z)
  allout[f'{base}-{lab}']=b
  print(base,lab,len(z),b['won'],b['held'],b['ours'],b['them'],b['before'],b[60]['techs']['gap'],b[100]['techs']['gap'])
 assert len({x['seed']for x,rs in allrows})==len(allrows)
 b=assess(allrows);allout[lab]=b
 print(lab,{k:v for k,v in b.items()if isinstance(k,str)})
 for t in [30,60,100,125,150]:
  v=b[t];print(t,v['n'],v['total'],' '.join(f"{k} {v[k]['us']}/{v[k]['best']} ({v[k]['front']})"for k in ['techs','science','cities','production','military']))
(LAB/'science-pressure.json').write_text(json.dumps(allout,indent=1)+'\n')
