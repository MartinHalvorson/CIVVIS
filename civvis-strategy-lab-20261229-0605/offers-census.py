"""Count visible offers, starts and completions by city. Keep turn and position to avoid name matching."""
from pathlib import Path
import os,json,collections as C,statistics as st
l=Path(os.environ['LAB']); wanted=set('OXFORD_UNIVERSITY ZOO STADIUM ARENA FACTORY RESEARCH_LAB UNIVERSITY LIBRARY BROADCAST_CENTER BROADWAY RUHR_VALLEY AMUNDSEN_SCOTT_RESEARCH_STATION HUEY_TEOCALLI COLOSSEUM BANK STOCK_EXCHANGE MARKET LIGHTHOUSE'.split())
items=['BUILDING_'+n for n in sorted(wanted)]+['DISTRICT_ENTERTAINMENT_COMPLEX','PROJECT_ENHANCE_DISTRICT_CAMPUS','PROJECT_CAMPUS_RESEARCH','DISTRICT_WATER_ENTERTAINMENT_COMPLEX']
stats=C.defaultdict(lambda:C.defaultdict(dict));projects=C.Counter();totals=C.Counter();g=0
for co in json.load((l/'cohort.json').open()):
 r=co['game']['row'];tag=r['tag'];p=l/'turns'/(tag+'.json')
 if not p.exists(): continue
 g+=1;seen=set()
 for t,pair in json.load(p.open()).items():
  a=pair[0]
  for c in a['cities']:
   for k in c['menu']:
    if k.startswith('PROJECT_'):projects[k]+=1
   key=f"{tag}/{c['x']}-{c['y']}"
   for k in items:
    name=k.split('_',1)[1].lower()
    key0=name in c['buildings'] or name in c['districts']
    if not (key0 or k==c['producing'] or k in c['menu']):continue
    q=stats[k][key];q.update(tag=tag,lane=r['target'],name=c['name'])
    if k in c['menu']:
     q.setdefault('offer',int(t));q.setdefault('quote',c['menu'][k]);q.setdefault('then',c['producing'])
     q['offers']=q.get('offers',0)+1
     if not c['producing']:q.setdefault('open',int(t));q['idle']=q.get('idle',0)+1
    if k==c['producing']:
     q.setdefault('queue',int(t));q['building']=q.get('building',0)+1
    if key0:q.setdefault('owned',int(t))
print(g,projects.most_common(6))
for k in sorted(stats):
 def line(xs):
  return ' '.join(str(len([x for x in xs if v in x])) for v in ['offer','open','queue','owned'])
 a=list(stats[k].values());s=[x for x in a if x['lane']=='science']
 print(k.split('_',1)[1],line(a),'Science',line(s),'games',len(set(x['tag'] for x in a)),len(set(x['tag'] for x in s)))
(l/'offers-census.json').write_text(json.dumps(stats,indent=1))
