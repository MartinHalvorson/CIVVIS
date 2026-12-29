import os,json,pathlib,statistics as st,collections as C
l=pathlib.Path(os.environ['LAB']);keys=['cities','population','production','science','culture','military','trade_routes','net_gold','treasury','districts','luxuries','amenity_balance']
def tiles(v,k=None):
 return sum(not a[2] and (not k or a[1]==k) for c in v['cities'] for a in c['improved'])
def study(group):
 result=[];a={r['seed']:r for r in map(json.loads,(l/group/'arm_baseline.jsonl').open()) if r['kind']=='game'}
 for p in sorted((l/'observe'/group/'base').glob('*.jsonl')):
  s=int(p.name.split('-')[0]);b=list(map(json.loads,p.open()));x=a[s];assert b[0]['seat']==x['seat']
  def first(f):return next((v['turn'] for v in b if f(v)),None)
  def count(f):return sum(f(c) for c in v['cities'])
  r=dict(seed=s,civ=x['civ'],seat=x['seat'],turn=x['turn'],win=x['win'],victory=x['victory'],losses=x['cities_lost_100'])
  for k in ['currency','horseback_riding','apprenticeship','education','machinery','industrialization','chemistry','rocketry','satellites','nanotechnology','smart_materials']:
   r[k]=first(lambda v:k in v['techs'])
  for k in ['political_philosophy','defensive_tactics','recorded_history','feudalism','civil_service','divine_right','the_enlightenment','globalization']:
   r[k]=first(lambda v:k in v['civics'])
  for k in ['monument','library','university','workshop','factory','research_lab','gov_science']:
   r[k]=first(lambda v:any(k in c['buildings'] for c in v['cities']))
  r['campus']=first(lambda v:any('campus' in c['districts'] or 'seowon' in c['districts'] for c in v['cities']))
  r['mine3']=first(lambda v:tiles(v,'mine')>=3)
  r['farm6']=first(lambda v:tiles(v,'farm')>=6)
  r['pad']=first(lambda v:any('spaceport' in c['districts'] for c in v['cities']))
  r['launch']=first(lambda v:any('launch_earth_satellite' in str(c['queue']) for c in v['cities']))
  r['project']=first(lambda v:any('launch_' in str(c['queue']) for c in v['cities']))
  r['last_seen']=b[-1]['turn']
  prog={}
  for v in b:
   t=v['turn']
   if t not in (30,50,60,70,80,100,120,150):continue
   ts=next((d for d in x['trace'] if d['turn']==t),None)
   if not ts:continue
   m={k:ts.get(k) for k in keys}
   m.update(mines=tiles(v,'mine'),farms=tiles(v,'farm'),improvements=tiles(v),builders=len(v['builders']),campus=count(lambda c:int('campus' in c['districts'] or 'seowon' in c['districts'])),charges=sum(o[2] for o in v['builders']))
   for k in ['university','monument','library','research_lab','workshop']:m[k]=count(lambda c:int(k in c['buildings']))
   prog[t]=m
  r['prog']=prog;result.append(r)
 assert len(result)==len(a)==32
 return result
def report(a,name):
 print(name,len(a),'T100 lost',sum(g['losses'] for g in a))
 for k in ['apprenticeship','mine3','education','feudalism','university','workshop','industrialization','chemistry','research_lab','rocketry','pad','project','smart_materials']:
  have=[r[k] for r in a if r[k]]
  print(k,len(have),round(st.median(have),1) if have else '-')
 for n,before,after in [('mines','mine3','apprenticeship'),('farms','farm6','feudalism')]:
  g=[r for r in a if r[after]]
  print(n,sum(r[before]!=None and r[before]<=r[after] for r in g),'of',len(g))
 for t in [50,70,100,120,150]:
  g=[r['prog'][t] for r in a if t in r['prog']]
  if not g:continue
  print('t',t,len(g),*[f'{k} {st.median(z[k] for z in g):.1f}' for k in ['cities','production','science','culture','campus','library','university','trade_routes','mines','improvements']])
x=[study(g) for g in ['feudal-unassisted','feudal-pilot']]
for r,s in zip(*x):assert (r['seed'],r['seat'],r['civ'])==(s['seed'],s['seat'],s['civ'])
for a,label in zip(x,['base','bonus']):report(a,label)
(l/'detailed-pace.json').write_text(json.dumps(x))
