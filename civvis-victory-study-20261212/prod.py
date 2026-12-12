from live_analysis import *
ORDER=('theater','holy','campus','trade','industrial','culture','faith','science','settler','builder','trader','other','wall','ranged','military','comm','def')
def cat(x):
 m={
 'theater':'DISTRICT_THEATER DISTRICT_ACROPOLIS','holy':'DISTRICT_HOLY_SITE DISTRICT_LAVRA','campus':'DISTRICT_CAMPUS DISTRICT_SEOWON DISTRICT_OBSERVATORY',
 'trade':'DISTRICT_COMMERCIAL_HUB DISTRICT_HARBOR DISTRICT_SUGUBA DISTRICT_COTHON DISTRICT_ROYAL_NAVY_DOCKYARD',
 'industrial':'DISTRICT_INDUSTRIAL_ZONE DISTRICT_HANSA DISTRICT_OPPIDUM',
 'culture':'BUILDING_AMPHITHEATER BUILDING_MARAE BUILDING_MUSEUM_ART BUILDING_MUSEUM_ARTIFACT BUILDING_BROADCAST_CENTER BUILDING_FILM_STUDIO BUILDING_MONUMENT',
 'faith':'BUILDING_SHRINE BUILDING_TEMPLE BUILDING_PRASAT BUILDING_STAVE_CHURCH',
 'science':'BUILDING_LIBRARY BUILDING_UNIVERSITY BUILDING_RESEARCH_LAB BUILDING_MADRASA BUILDING_NAVIGATION_SCHOOL',
 'settler':'UNIT_SETTLER','builder':'UNIT_BUILDER','trader':'UNIT_TRADER','wall':'BUILDING_WALLS BUILDING_CASTLE BUILDING_STAR_FORT',
 'ranged':'UNIT_SLINGER UNIT_ARCHER UNIT_CROSSBOWMAN UNIT_FIELD_CANNON',
 'comm':'BUILDING_GRANARY BUILDING_WATER_MILL BUILDING_PALGUM BUILDING_MARKET BUILDING_LIGHTHOUSE',
 'other':'UNIT_SPY UNIT_SCOUT UNIT_ARCHAEOLOGIST UNIT_ENGLISH_RANGER UNIT_RANGER UNIT_MILITARY_ENGINEER UNIT_NATURALIST UNIT_MISSIONARY UNIT_GURU UNIT_INQUISITOR UNIT_APOSTLE UNIT_ROCK_BAND UNIT_RELIGIOUS_SETTLER'}
 for k,v in m.items():
  if x in v.split():return k
 return 'military' if x.startswith('UNIT_') else 'other'
from functools import lru_cache
cat=lru_cache(maxsize=None)(cat)
def build():
 out=[]
 for r in marked():
  maps,*_=load_marks(r)
  q={}
  q['tag']=r['tag']
  for lo,hi in [(1,60),(61,100),(101,140),(1,100)]:
   if hi not in maps:continue
   ll=[x for k,x in sorted(maps.items())if lo<=k<=hi]
   g=Counter(cat(v)for x in ll for v in x['building'])
   ct=sum(g.values());total=sum(x['cities'] for x in ll)
   q[f'observed{hi}']=ct;q[f'cities{hi}']=total;q[f'coverage{hi}']=ct/max(total,1)
   g['def']=g['wall']+g['military']+g['ranged']
   for k in ORDER:q[k+str(hi)]=100*g[k]/max(1,ct)
   cards=Counter(p for x in ll for p in x.get('policies',[]) if p)
   q['policies'+str(hi)]=dict(cards)
  out.append(q)
 (d/'prod.json').write_text(json.dumps(out))
def show():
 prod=json.loads((d/'prod.json').read_bytes())
 ps={r['tag']:r for r in prod}
 cult=marked('culture')
 def get(a):return [ps[r['tag']]for r in a]
 x=[('won',get([r for r in cult if r['own']])),('lost',get([r for r in cult if not r['own']]))]
 x+=[(k,get(g))for k,g in group(cult,['Nov16-21','T7 pre','T7 cut','T11 restored','T11 290'])]
 describe(x,'coverage100 cities100 '+' '.join(k+'100'for k in ORDER)+' def60 def140 theater60 holy60 trade60')
 for k,g in x:
  cg=Counter()
  for r in g:cg.update(r.get('policies100')or{})
  print(k,[f"{c.removeprefix('POLICY_')} {n/len(g):.1f}" for c,n in cg.most_common(12)])
if __name__=='__main__':build();show()
