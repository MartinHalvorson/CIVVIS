"""Condense the first usable board each turn and preserve host offers and receipts."""
from pathlib import Path
import json, gzip,sys,collections
labs=['BUILDING_LIBRARY','BUILDING_UNIVERSITY','BUILDING_RESEARCH_LAB']
families=[['BUILDING_LIBRARY'],['BUILDING_UNIVERSITY','BUILDING_MADRASA'],['BUILDING_RESEARCH_LAB']]
campus=['DISTRICT_CAMPUS','DISTRICT_SEOWON','DISTRICT_OBSERVATORY']
grants='PROJECT_ENHANCE_DISTRICT_CAMPUS'
oxford='BUILDING_OXFORD_UNIVERSITY'
def reduce_case(case):
 base=Path("read");base.mkdir(exist_ok=True)
 output=base/(case['tag']+'.json.gz')
 if output.exists():return
 keys={b for group in families for b in group}|{grants,oxford,'DISTRICT_SPACEPORT','DISTRICT_CAMPUS','BUILDING_FACTORY','BUILDING_COAL_POWER_PLANT','BUILDING_OIL_POWER_PLANT','BUILDING_POWER_PLANT'}
 states=[];events=[];prev=None;graph={}
 for l in gzip.open(case['file']):
  if b'"kind": "state"' not in l and b'"kind":"state"'not in l:
   if len(l)<3400 and b'order_'in l and (b'produce'in l or b'research'in l or b'purchase'in l):
    event=json.loads(l)
    if event.get('kind','').startswith("order_"):events.append(event)
   continue
  if b'"frame": 0,' not in l and b'"frame":0,' not in l and b'"frame"' in l:continue
  s=json.loads(l)
  if s.get('terminal_snapshot') or s['turn']==prev:continue
  prev=s['turn']
  assert s['run']==case['tag']
  if s['turn']<32:continue
  for k in s.get('research_tree',[]):graph[k['t']]=k.get('requires',[])
  cities=[]
  for c in s['cities']:
   got=set(c.get('buildings',[]))-set(c.get('pillaged_buildings',[]))
   ds=[d['type'] for d in c.get('districts',[]) if d.get('complete') and not d.get('pillaged')]
   cities.append(dict(id=c['id'],name=c['name'],xy=[c['x'],c['y']],has=[bool(got.intersection(g)) for g in families],
    campus=bool(set(ds)&set(campus)),space='DISTRICT_SPACEPORT'in ds,zone='DISTRICT_INDUSTRIAL_ZONE'in ds,
    built=sorted(got),damaged=c.get('pillaged_buildings',[]),wonders=c.get('wonders',[]),
    gov=any(g.get('established') and g.get('city')==c['id'] and g['type']=='GOVERNOR_THE_EDUCATOR' for g in s.get('governors',[])),
    hp=c.get('damage',0),pop=c.get('pop'),prod=c.get('production',0),sci=c.get('yields',{}).get('science',0),power=c.get('power'),
    head=c.get('producing'),invested=c.get('production_progress'),left=c.get('production_turns'),
    offers={x['t']:x for x in c.get('buildable',[])if x['t'] in keys},buy={x['t']:x for x in c.get('purchasable',[]) if x['t'] in keys}))
  row={k:s.get(k) for k in ('turn','science','research','research_progress','gold','gold_per_turn','techs','boosted_techs','research_quotes','science_projects','dvp','science_victory_points')}
  row.update(war=any(x.get('at_war') for x in s['rivals']),cities=cities)
  states.append(row)
 with gzip.open(output,'wt',compresslevel=1) as f:json.dump(dict(states=states,events=events,graph=graph),f)
def load(tag):
 with gzip.open('read/'+tag+'.json.gz') as f:return json.load(f)
if __name__=='__main__':
 for n,c in enumerate(json.load(open('cases.json'))):
  if c['group']!=sys.argv[1]:continue
  reduce_case(c)
  if n%10==0:print(n,c['tag'],flush=True)
