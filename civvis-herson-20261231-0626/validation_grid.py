from follow import *
from pprint import pprint
q=next(q for q in group('check')if q['tag'].endswith("033921Z"))
for line in gzip.open(q['file']):
 if b'"kind": "state"'not in line or b'"turn": 158,'not in line:continue
 x=json.loads(line)
 print(x['run'],x['turn'],x['frame'],spots(x))
 for c in x['cities']:
  if 'BUILDING_RESEARCH_LAB' in c['buildings'] or 'BUILDING_COAL_POWER_PLANT'in c['buildings']:
   print(c['name'],ident(c),dark(c),c['power'],[hexdist(ident(c)[1:],p,74)for p in spots(x)], [d['type']for d in c['districts'] if d.get('pillaged')],c.get('pillaged_buildings'))
 break
