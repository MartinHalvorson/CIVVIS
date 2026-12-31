from machine import *
power_plants={'BUILDING_COAL_POWER_PLANT','BUILDING_OIL_POWER_PLANT'}
candidates=[]
for q in json.load(open('cases.json')):
 conditions=collections.Counter()
 for l in gzip.open(q['file']):
  if b'"kind": "state"'not in l or b'POWER_PLANT'not in l:continue
  x=json.loads(l)
  if x.get('terminal_snapshot'):continue
  for c in x['cities']:
   for kind in set(c.get('pillaged_buildings',[]))&power_plants:
    conditions[kind]+=1
 if conditions:
  print(q['tag'],dict(conditions),flush=True);candidates.append(q['tag'])
print(len(candidates))
Path('damaged-plants.json').write_text(json.dumps(candidates))
