"""Inspect the first observed board of each turn, and its final policy/production readback."""
from pathlib import Path
import gzip,io,json,os,statistics,collections
import live_status as live
lab=Path(os.environ['LAB'])
ref=(lab/'start-revisions.txt').read_text().splitlines()[1]
cohort=json.loads((lab/'cohort.json').read_text())
bytag={v['game']['row']['tag']:v for v in cohort}
def tagpaths():
 for t in bytag:
  if live.segment(t):continue
  yield f'runs/{t}/events.jsonl.gz'
dest=lab/'turns';dest.mkdir(exist_ok=True)
def clean(x):return x.split('_',1)[-1].lower() if isinstance(x,str) else x
def trim(c):
 return {k:c.get(k) for k in ('id','name','pop','housing','amenities','amenities_needed','happiness_yield_mult','happiness_growth_mult','housing_growth_mult','food_surplus','growth_turns','production','food','growth_threshold','district_capacity','producing','production_progress','production_turns','loyalty','x','y','capital','food_favored','production_favored','yields')}|{'districts':[clean(d['type']) for d in c['districts'] if d.get('complete')],'building_districts':[clean(d['type']) for d in c['districts'] if not d.get('complete')],'buildings':list(map(clean,c['buildings'])),'menu':{b['t']:[b.get('c'),b.get('p'),b.get('pr')] for b in c.get('buildable',[]) if isinstance(b,dict) and 't' in b},'worked':[e.get('yields',{}) for e in c.get('worked',[])]}
def abstract(d):
 return {k:d.get(k) for k in ('turn','frame','culture','science','gold','gold_per_turn','faith','faith_per_turn','military','government','pantheon','policy_change','research','trade_capacity','trade_routes','governors','dedications','golden_age','world_era')}|{k:list(map(clean,d.get(k,[]))) for k in ('civics','boosted_civics','techs','boosted_techs','policies','available_policies')}|{'cities':[trim(c) for c in d.get('cities',[])],'builders':[[u['id'],u.get('build_charges'),u.get('x'),u.get('y')] for u in d.get('units',[]) if u.get('kind')=='UNIT_BUILDER'],'hostiles':len(d.get('hostiles',[])),'can':[clean(c['t']) for c in d.get('civic_tree',[]) if c.get('can_progress')]}
for p,b in live.tree_blobs(Path.cwd(),ref,list(tagpaths())):
 t=p.split('/')[1]
 if (dest/(t+'.json')).exists():continue
 turns={}
 with gzip.GzipFile(fileobj=io.BytesIO(b)) as f:
  for l in f:
   if b'"kind": "state"' not in l and b'"kind":"state"' not in l:continue
   d=json.loads(l)
   if d.get('kind')!='state': continue
   a=abstract(d);n=a['turn']
   if n not in turns:turns[n]=[a]
   elif len(turns[n])==1:turns[n].append(a)
   else:turns[n][-1]=a
 if turns:
  (dest/(t+'.json')).write_text(json.dumps(turns,separators=(',',':')))
  print(t,len(turns),min(turns),max(turns))
print('total',len(list(dest.glob('*.json'))))
