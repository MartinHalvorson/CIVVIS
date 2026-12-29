import json,gzip,collections as C
from pairs import LAB,digest
games=json.load(open('uu-host/manifest.json'))
out={}
for g in games:
 f=LAB/'uu-host'/(g['tag']+'.gz');assert digest(f)==g['opening']
 sample=[];result=C.Counter()
 with gzip.open(f) as src:
  for row in map(json.loads,src):
   if row.get('kind')!='state' or row.get('turn')<15:continue
   if row['turn']>28:break
   result['frames']+=1
   cap=next((c for c in row['cities'] if c.get('capital')),None)
   if not cap or len(row['cities'])>2 or cap.get('max_wall_damage',0)>0:continue
   result['unwalled']+=1
   menu=cap.get('purchasable',[])
   if menu: result['priced']+=1
   for item in menu:
    if any(x in str(item).upper() for x in ['PITATI','HULCHE','UNIT_ARCHER']):
     result['offered']+=1
     sample.append([row['turn'],row.get('frame',0),row.get('gold'),item])
 print(g['civ'],g['tag'][-15:],dict(result),str(sample[:1])[:123])
 out[g['tag']]=[result,sample]
json.dump(out,open('contact-check.json','w'),indent=1)
