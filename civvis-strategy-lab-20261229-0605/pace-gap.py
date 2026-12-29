"""Compare native and modelled levels only, separate modes and medians conditional on live cities."""
from pathlib import Path
from pairs import LAB
import json,collections as cc,statistics as st,sys
def read(p):return json.loads(p.read_text())
metrics=['cities','pop','prod','science','culture','routes','cap','routes_missing','size','perpop','scienceper','cultureper','tradefull','military','food']
groups=cc.defaultdict(list)
def put(name,t,c,p,prod,science,culture,routes,cap,military,food):
 if not c or not p:return
 a=dict(cities=c,pop=p,prod=prod,science=science,culture=culture,routes=routes,cap=cap,routes_missing=max(cap-routes,0),size=p/c,perpop=prod/p,scienceper=science/p,cultureper=culture/p,tradefull=routes>=cap,military=military,food=food)
 groups[name,t].append(a)
T=[40,60,80,100]
for q in read(LAB/'cohort.json'):
 r=q['game']['row'];p=LAB/'turns'/(r['tag']+'.json')
 if not p.exists():continue
 data=read(p)
 for t in T:
  if str(t) not in data:continue
  v=data[str(t)][0];cities=v['cities'];n=sum(c['pop'] for c in cities)
  for name in (['live','live-sci'] if r['target']=='science' else ['live']):
   put(name,t,len(cities),n,sum(c['yields']['production'] for c in cities),v['science'],v['culture'],len(v['trade_routes']),v['trade_capacity'],v['military'],sum(c['yields']['food'] for c in cities))
for label,name in [('iz-whole','mixed'),('iz-science','assisted'),('unassist-production','no-bonus'),('feudal-unassisted','no-bonus')]:
 d=LAB/label;m=read(d/'manifest.json')
 for b in m.get('confirm_runs',[m]):
  for x in map(json.loads,open(b['baseline_jsonl'])):
   if x['kind']!='game':continue
   for z in x['trace']:
    if z['turn'] not in T or not z['alive']:continue
    for grp in ([name,'mixed-sci'] if name=='mixed' and x['player_target']=='science' else [name]):
     put(grp,z['turn'],z['cities'],z['population'],z['production'],z['science'],z['culture'],z['trade_routes'],z['trade_capacity'],z['military'],z['food'])
out={}
for t in T:
 for name in ['live','mixed','mixed-sci','live-sci','no-bonus','assisted']:
  vals=groups[name,t]
  m={k:st.median(q[k] for q in vals) for k in metrics}
  m['nonfull']=sum(q['routes_missing']>0 for q in vals);m['n']=len(vals)
  out.setdefault(name,{})[t]=m
  if t in (60,100):print(t,f"{name:10}",m['n'],' '.join(f"{m[k]:.1f}" for k in metrics[:8]+['size','perpop','scienceper']),m['nonfull'])
(LAB/'pace-gap.json').write_text(json.dumps(out,indent=2)+'\n')
