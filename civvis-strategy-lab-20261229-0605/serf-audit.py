"""Link observed Builder births to final production and opening policy window. No game orders."""
from pairs import LAB
import json,statistics as st,collections as C
def load(p):return json.loads(p.read_text())
births=[];openings=[]
for x in load(LAB/'cohort.json'):
 tag=x['game']['row']['tag'];s=x['summary'];lane=s['victory_target'];p=LAB/'turns'/(tag+'.json')
 if not p.exists():continue
 d={int(k):v for k,v in load(p).items()};seen=set()
 off=s.get('victories_off',[])
 scope=lane=='science' and all(v in off for v in ['VICTORY_RELIGIOUS','VICTORY_DIPLOMATIC']) and s['speed']=='GAMESPEED_ONLINE'
 for t in sorted(d):
  first=d[t][0];end=d[t][-1]
  if t-1 in d:
   before=d[t-1][0];after=d[t-1][-1];policy=before.get('policy_change') or {}
   free=policy.get('unlock_cost')==0 and not policy.get('made')
   def serf(a):return next((k for k in ['public_works','serfdom','ilkum'] if k in a['policies']),None)
   def meta(c):
    prev=next((z for z in before['cities'] if z['id']==c['id']),{})
    quote=c['menu'].get('UNIT_BUILDER') or [None]*3
    return dict(tag=tag,lane=lane,scope=scope,t=t,city=c['name'],cities=len(before['cities']),prep=prev.get('producing')=='UNIT_BUILDER',building=c['producing']=='UNIT_BUILDER',turns=c['production_turns'],quote=quote,progress=c['production_progress'],yield_prod=c['production'],free=free,policy_before=serf(before),policy_after=serf(after),planning='urban_planning' in before['policies'],colonization='colonization' in before['policies'],menu='serfdom' in before.get('available_policies',[]),in_era='feudalism' in before['civics'] and 'civil_engineering' not in before['civics'],settling=any(q['producing']=='UNIT_SETTLER' for q in after['cities']))
   for uid,ch,xu,yu in first['builders']:
    if uid in seen:continue
    c=next((z for z in after['cities'] if (z['x'],z['y'])==(xu,yu)),None)
    if c:births.append(dict(uid=uid,charges=ch,**meta(c)))
   if free:
    for c in after['cities']:
     if c['producing']=='UNIT_BUILDER' and c['production_turns'] in (1,2):openings.append(meta(c))
  for w in d[t]:seen.update(u[0]for u in w['builders'])
(LAB/'serf-audit.json').write_text(json.dumps(dict(births=births,openings=openings),indent=1))
for k,f in [('all',lambda r:True),('science',lambda r:r['lane']=='science'),('narrow',lambda r:r['scope'])]:
 e=[r for r in births if f(r)and r['in_era'] and r['building']]
 v=[r for r in openings if f(r) and r['in_era'] and not r['settling'] and r['menu'] and r['policy_after']!='serfdom']
 print(k,len(e),'queued births',C.Counter((r['policy_after'],r['charges'])for r in e))
 print('missed free',C.Counter((r['planning'],r['colonization'],r['prep'])for r in v))
 if k=='narrow':
  for r in v[:5]: print({p:r[p] for p in ('t','city','cities','turns','progress','quote','policy_after','planning')})
