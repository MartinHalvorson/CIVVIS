"""Aggregate first board of each turn per game in a frozen pre-screen cohort."""
import os,json,pathlib,collections as C,statistics as st
l=pathlib.Path(os.environ['LAB']);dist=json.load(open('data/districts.json'))
def spec(s): return s!='wonder' and dist.get(s,{}).get('specialty',True)
M={n:y for n,y in zip([-50,-7,-6,-4,-2,0,3,5],[-100,-60,-30,-20,-10,0,10,20])}
rules=json.load(open("data/parameters.json"))
def one(row):
 p=l/'turns'/(row['tag']+'.json')
 if not p.exists():return
 q=C.Counter(); d=json.loads(p.read_text()); turns={}
 for t,raw in d.items():
  t=int(t)
  if t<50 or t>140:continue
  b=raw[0];pol=set(b['policies']);can=set(b['available_policies'])|pol; c=b['cities']
  free=b.get('policy_change') or {};free=free.get('unlock_cost')==0 and not free.get('made')
  q['turns']+=1;z=C.Counter()
  for k in ['retainers','liberalism','natural_philosophy','feudal_contract','serfdom','public_works','rationalism','conscription','medina_quarter','urban_planning']:
   if k in can:q[k+'_can']+=1
   if k in pol:q[k]+=1
  for ct in c:
   u=ct['amenities']-ct['amenities_needed'];h=ct['housing']-ct['pop'];mult=ct['happiness_yield_mult']
   slots=sum(map(spec,ct['districts']));f=sum(map(spec,ct['building_districts']))
   prod=ct['yields']['production'];sc=ct['yields']['science']
   z['cities']+=1;z['prod']+=prod;z['sci']+=sc
   if mult<0:z['unhappy']+=1;z['prod_unhappy']+=prod;z['sci_unhappy']+=sc
   if mult>0:z['happy']+=1
   if mult>=20:z['ecstatic']+=1
   if u in (-1,2,4) and slots>=2:
    z['can_cross']+=1
    if 'liberalism' in can and 'liberalism' not in pol:
     z['missed_lib']+=1;z['missed_sci']+=sc;z['missed_prod']+=prod
   if h<2:z['housing']+=1
   if h>=2 and ct['food_surplus']<=0:z['food']+=1
   cap=ct['district_capacity']
   if cap!=None:
    if slots+f>cap:z['over']+=1
    if slots<cap==slots+f:z['full_with_placement']+=1
   if any(x.get('food',0)+x.get('production',0)<3 for x in ct['worked']):z['weak_work']+=1
  if z['missed_lib']>=2:
   q['multi']+=1
   if free:q['multi_free']+=1
  turns[t]=z;q.update(z)
 return dict(tag=row['tag'],lane=row['target'],won=row['outcome']=='win',total=q,turns=turns)
allrows=[x for d in json.loads((l/'cohort.json').read_text()) if (x:=one(d['game']['row']))]
(l/'development.json').write_text(json.dumps(allrows))
for target in ['science','religious','diplomatic','all']:
 zz=[x for x in allrows if target=='all' or x['lane']==target];s=sum([x['total'] for x in zz],C.Counter())
 print(target,len(zz),'turns',s['turns'],'city turns',s['cities'],'unhappy/happy/ecstatic/housing/food/overincl/fullw',*[round(100*s[i]/s['cities'],1) for i in ['unhappy','happy','ecstatic','housing','food','over','full_with_placement']],'multi, free',s['multi'],s['multi_free'])
 print({k:f"{s[k]}/{s[k+'_can']}" for k in ['retainers','liberalism','natural_philosophy','feudal_contract','serfdom','public_works','rationalism','conscription','urban_planning']})
