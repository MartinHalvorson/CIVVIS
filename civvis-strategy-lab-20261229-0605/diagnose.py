import os,json,pathlib,collections,math,statistics
from statistics import median
lab=pathlib.Path(os.environ['LAB'])
fs=json.loads((lab/'findings.json').read_text())
def read(d):
 return {int(k):v[0] for k,v in json.loads((lab/'turns'/(d['game']+'.json')).read_text()).items()}
def camp(c):
 return bool(set(c['districts']) & {'campus','seowon','observatory'})
def disk(c):
 return sum(k not in ['wonder','city_center','aqueduct','bath','neighborhood','mbanza','dam','canal','spaceport'] for k in c['districts'])
def ready(c):
 return any(k in c['menu'] for k in ['DISTRICT_CAMPUS','DISTRICT_SEOWON','DISTRICT_OBSERVATORY'])
def item(c):
 return (c['producing'] or 'EMPTY').split('_',1)[-1].lower()
def totals(b):
 cc=b['cities'];rd=b['trade_routes'] or []
 def cnt(f):return sum(map(f,cc))
 return {'sci':b['science'],'cul':b['culture'],'prod':cnt(lambda c:c['yields']['production']),'gold':b['gold'],'cities':len(cc),'pop':cnt(lambda c:c['pop']),'amenity':cnt(lambda c:c['amenities']<c['amenities_needed']),'housing':cnt(lambda c:c['housing']<=c['pop']),'slot':cnt(lambda c:c['pop']%3==0 and c['district_capacity']<=disk(c)),'camp':cnt(camp),'lib':cnt(lambda c:'library' in c['buildings']),'uni':cnt(lambda c:'university' in c['buildings']),'market':cnt(lambda c:'market' in c['buildings'] or 'lighthouse' in c['buildings']),'trade':len(rd),'ft':sum(r['destination_player']!=0 for r in rd),'tech':len(b['techs']),'civics':len(b['civics'])}
def summarize(lane):
 raw=[(v,read(v)) for v in fs if lane=='all' or v['lane']==lane]
 for t in [50,75,100,125]:
  data=[totals(a[t]) for v,a in raw if t in a];print(lane,t,len(data),{k:round(median(row[k] for row in data),1) for k in data[0]})
 if lane!='science':return
 at=collections.Counter();opportunities=collections.defaultdict(collections.Counter);routes=collections.Counter()
 for f,game in raw:
  last_active={}
  for t,b in game.items():
   if not 50<=t<=110:continue
   for c in b['cities']:
    at['city turns']+=1
    if c['pop']>=4:at['pop>=4']+=1
    if not camp(c):
     at['no campus']+=1
     if c['pop']>=4:at['developed no campus']+=1
     if ready(c):
      at['can start']+=1
      if c['pop']>=4:opportunities['developed no campus'][item(c)]+=1
     else:
      at['no offer']+=1
      if c['district_capacity']<=disk(c):
       at['no slots']+=1;at['next pop']+=(c['pop']%3==0)
    else:
     if 'BUILDING_LIBRARY' in c['menu']:opportunities['library'][item(c)]+=1
     if 'BUILDING_UNIVERSITY' in c['menu']:opportunities['university'][item(c)]+=1
   for r in b['trade_routes'] or []:
    if r.get('trader') in last_active and last_active[r['trader']]==(r['origin'],r['destination'],r['destination_player']):continue
    last_active[r.get('trader')]=(r['origin'],r['destination'],r['destination_player'])
    co=next((c for c in b['cities'] if c['id']==r['origin']),None)
    routes['all']+=1
    if r['destination_player']==0:
     routes['domestic']+=1
     if co:
      routes['cap']+=bool(co['capital']);routes['food capped']+=co['pop']>=co['housing'];routes['underfour']+=co['pop']<4
      routes['capped with alternatives']+=co['pop']>=co['housing'] and any(c['pop']<4 and c['housing']-c['pop']>=2 for c in b['cities'])
    else:routes['foreign']+=1
 print(at)
 for k,o in opportunities.items():print(k,sum(o.values()),o.most_common(15))
 print(routes)
if __name__=='__main__':
 summarize('science')
 summarize('diplomatic')
