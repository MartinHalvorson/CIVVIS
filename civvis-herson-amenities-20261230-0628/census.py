import json,gzip,collections as C,sys,statistics as st
from pathlib import Path
def read(r):
 d={};summary=[]
 for l in gzip.open(r['file']):
  if b'LUXURY_ANY' in l or b'buy_no_luxury' in l:
   x=json.loads(l)
   if x['kind'] not in ['deal_offer','deal_closed','order_verified','order_failed']:continue
   t=x.get('asked_turn') or x.get('turn')
   if t not in d:continue
   d[t][x['kind']].append({k:x[k] for k in ['target','from','subject','want','reason','gave','pay','ceiling','verb','asked_verb','submitted','sent'] if k in x})
  elif b'"kind": "state"' in l or b'"kind":"state"' in l:
   x=json.loads(l);t=x['turn']
   if t in d or x.get('terminal_snapshot'):continue
   cities=[(c['amenities']-c['amenities_needed'],c.get('happiness_yield_mult'))for c in x['cities'] if c.get('amenities')!=None and c.get('amenities_needed',-1)>=0]
   summary.extend(cities)
   d[t]=dict(t=t,tag=r['tag'],frame=x.get('frame',0),cities=cities,gold=x['gold'],gpt=x.get('gold_per_turn'),lux=x.get('luxury_counts',{}),unpriced=[str(y['player']) for y in x['rivals'] if y.get('luxury_asks_unpriced')],menu={str(y['player']):y.get('tradeable_luxuries',[]) for y in x['rivals'] if not y.get('at_war')},deal_offer=[],deal_closed=[],order_verified=[],order_failed=[])
 return dict(tag=r['tag'],label=r['label'],lane=r['lane'],cities=summary,rounds=[x for x in d.values() if x['deal_offer'] or x['order_verified'] or x['order_failed'] or x['t']%6 in (1,4)])
for label in sys.argv[1:]:
 rows=[read(r) for r in json.load(open('cases.json')).values() if r['label']==label]
 json.dump(rows,open(label+'.json','w'),separators=(',',':'))
 city=C.Counter(tuple(c)for r in rows for c in r['cities']);print(label,len(rows),sum(city.values()),city.most_common(10))
 rounds=[d for r in rows for d in r['rounds']]
 offers=[(d,x)for d in rounds for x in d['deal_offer']]
 print('rounds',len(rounds),'offered',len(offers),'closed',sum(len(d['deal_closed'])for d in rounds),'reasons',C.Counter(x['reason']for d,x in offers))
 missed=[d for d,x in offers if x['reason']=='buy_no_luxury']
 print('no_luxury',len(missed),len(set(d['tag']for d in missed)))
 for d in missed[:7]:print(d['tag'],d['t'],{x.get('target'): [d['menu'].get(str(x.get('target'))),x.get('want')] for x in d['deal_offer']})
