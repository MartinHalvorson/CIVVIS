"""Reproducible census for seven fixed opening recordings. No wins inferred."""
from pathlib import Path
import json,os,statistics as st,collections as co
lab=Path(os.environ['LAB']);cohort=json.loads((lab/'cohort.json').read_text())
fs={x['game']:x for x in json.loads((lab/'findings.json').read_text())}
def med(xs):
 xs=[x for x in xs if x!=None]
 return round(st.median(xs),2) if xs else None
def read(row):
 return {int(t):frames for t,frames in json.loads((lab/'turns'/(row['tag']+'.json')).read_text()).items()}
def city_at(game,t,pos,last=False):
 frames=game.get(t)
 return next((c for c in frames[-1 if last else 0]['cities'] if (c['x'],c['y'])==pos),None) if frames else None
def build(b):
 return (b['producing'] or '_idle').split('_',1)[1].lower()
def initial(b):return b[0]
def pxy(c):return c['x'],c['y']
DISTRICTS={'campus','seowon','observatory'}
def counts(game,r,s):
 f=fs[r['tag']];x={'tag':r['tag'],'civ':f['civ'],'rival':s.get('rival_mods_active') or ['stock'],'victories_off':s['victories_off'],'turns':f['reach'],'won':f['win'],'revisions':s['decider_revisions'],'gov':f['divine']}
 x['defensive']=dt=f['defensive'];x['feudal']=fd=f['feudal'];x['wait']=fd-dt if dt and fd else None
 x['serfdom']=f['serf'];x['offered']=f['offered'];x['public_works']=f['public']
 x['observations']=[];seen=set()
 if dt and fd:
  for t,(a,*_) in game.items():
   for uid,ch,px,py in a['builders']:
    if uid in seen:continue
    seen.add(uid)
    if not dt<t<=fd or ch not in [3,4]:continue
    before=city_at(game,t-1,(px,py));final=city_at(game,t-1,(px,py),True)
    b=game.get(t-1,[{}])
    x['observations'].append(dict(turn=t,id=uid,charges=ch,prior=bool(before and build(before)=='builder'),last=bool(final and build(final)=='builder'),serf='serfdom' in b[-1].get('policies',[])))
 x['forced']=len(s.get('forced') or [])
 v=s.get('genome_treatments') or {};x['genes']={k:k in (v.get('treatments') or []) for k in ['builder-charge-window','trade-growth-to-district','magnus-follows-settlers','science-specializes-earlier','trade-district-before-the-library','early-route-feeds-production','science-road-builds-its-eurekas','production-first','builders-cover-the-worked-backlog']}
 x['offerings']=[];visits=co.defaultdict(dict);tally=co.Counter();choices=co.defaultdict(co.Counter)
 for t,frames in game.items():
  b=frames[0]
  for c in b['cities']:
   visits[pxy(c)][t]=c
   if not 50<=t<=110:continue
   tally['city_turns']+=1;pop=c['pop']
   a=c.get('amenities');nn=c.get('amenities_needed')
   if a!=None and nn!=None and a<nn:tally['short_amenities']+=1
   ds=sum(d not in ['wonder','city_center','aqueduct','bath','neighborhood','mbanza','dam','canal','spaceport'] for d in c['districts']+c['building_districts'])
   if pop in [3,6,9] and c['district_capacity']<=ds:
    tally['one_short_full']+=1
    if c['housing']>=pop+2:tally['one_short_room']+=1
    if c['food_surplus']<=0:tally['one_short_hungry']+=1
   if 'BUILDING_UNIVERSITY' in c['menu']:
    tally['univ_offered']+=1
    choices['univ'][build(c)]+=1
    l=city_at(game,t,pxy(c),True);choices['univ_last'][build(l) if l else 'missing']+=1
    if build(c)=='idle':
     choices['univ_empty'][build(l) if l else 'missing']+=1
  if t in (50,75,100):
   x[str(t)]={'cities':len(b['cities']),'science':b['science'],'culture':b['culture'],'population':sum(c['pop'] for c in b['cities']),'production':sum(c['yields']['production'] for c in b['cities']),'routes':len(b['trade_routes']),'trade_capacity':b['trade_capacity'],'districts':sum(len(c['districts']) for c in b['cities'])}
   for item in ('library','university','market','bank','workshop','campus','commercial_hub','industrial_zone','monument','water_mill','lighthouse'):
    x[str(t)][item]=sum(int(item in c['buildings']+c['districts'] or item=='campus' and DISTRICTS.intersection(c['districts'])!=set()) for c in b['cities'])
 for pos,city in visits.items():
  for item in ('campus','library','university','market','industrial_zone','commercial_hub','bank'):
   names=DISTRICTS if item=='campus' else {item}
   offers=[t for t,c in city.items() if any(any((prefix+n).upper() in c['menu'] for prefix in ['BUILDING_','DISTRICT_']) for n in names)]
   if not offers or min(offers)>110:continue
   t0=min(offers)
   before=[t for t,c in city.items() if any(n in c['buildings'] or n in c['districts'] for n in names)]
   if before and min(before)<=t0:continue
   first=[t for t,c in city.items() if any(n==build(c) or n in c['building_districts'] for n in names)]
   first=min(first) if first else None
   x['offerings'].append(dict(pos=pos,item=item,turn=t0,first=first,done=min(before) if before else None,observed_to=max(city),was=build(city[t0]),pop=city[t0]['pop']))
 x['tally']=dict(tally);x['choices']=dict(choices)
 return x
def all_seats():
 return [counts(read(k['game']['row']),k['game']['row'],k['summary']) for k in cohort if k['game']['row']['target']=='science']
if __name__=='__main__':
 data=all_seats()
 (lab/'econ-table.json').write_text(json.dumps(data,indent=1)+'\n')
 print([(v['civ'],v['rival'],v['victories_off'],v['wait']) for v in data])
 obs=[b for v in data for b in v['observations']];print('builders',len(obs),'first and last',sum(b['prior'] for b in obs),sum(b['last'] for b in obs))
 print('games genes',sum((co.Counter(v['genes']) for v in data),co.Counter()))
 print('all',sum((co.Counter(v['tally']) for v in data),co.Counter()))
 print('empty->',sum((co.Counter(v['choices'].get('univ_empty',{})) for v in data),co.Counter()).most_common(7))
 for n in ('campus','library','university','market','commercial_hub','industrial_zone','bank'):
  offers=[o for v in data for o in v['offerings'] if o['item']==n]
  begun=[o for o in offers if o['first']!=None];done=[o for o in offers if o['done']!=None]
  print(n,'offered by t110',len(offers),'start',len(begun),'done',len(done),'median waits to start/done',med([o['first']-o['turn'] for o in begun]),med([o['done']-o['turn'] for o in done]),'10-turn gap',sum((o['first'] or o['done'] or o['observed_to'])-o['turn']>=10 for o in offers))
