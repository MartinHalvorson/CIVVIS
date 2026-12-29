import os,json,pathlib,sys,statistics as st,collections as C
from pairs import summary,LAB
def marks(path):
 seen=set();first={};bs=[];tiles={};prior={};census={};history=[]
 for b in map(json.loads,path.open()):
  t=b['turn'];pol=set(b['policies']);cities=b['cities']
  for k in ('defensive_tactics','feudalism','divine_right','recorded_history','civil_engineering','political_philosophy'):
   if k in b['civics']:first.setdefault(k,t)
  for k in ('urban_planning','serfdom','natural_philosophy','public_works','colonization','ilkum'):
   if k in pol:first.setdefault(k,t)
  if b['gov'] in ('monarchy','merchant_republic','theocracy'):first.setdefault('second',t)
  for uid,pos,c,m in b['builders']:
   if uid in seen:continue
   seen.add(uid);was=prior.get(tuple(pos)) or {}
   bs.append(dict(t=t,ch=c,serf='serfdom' in pol,public='public_works' in pol,queued=was.get('unit')=='builder',id=uid))
  locations={tuple(p):(q,cut,resource) for c in cities for p,q,cut,resource in c['improved']}
  census[t]=dict(policies=pol,build_jobs=sum((c.get('queue') or {}).get('unit')=='builder' for c in cities),
     standing=sum(not v[1] for v in locations.values()),mines=sum(v[0]=='mine' and not v[1] for v in locations.values()),
     farms=sum(v[0]=='farm' and not v[1] for v in locations.values()),damaged=sum(v[1] for v in locations.values()),
     new_tiles=sum(not v[1] and pos not in tiles for pos,v in locations.items()),
     libraries=sum('library' in c['buildings'] for c in cities),universities=sum('university' in c['buildings'] for c in cities),
     campuses=sum(any(k in c['districts'] for k in ['campus','seowon','observatory']) for c in cities),
     hubs=sum('commercial_hub' in c['districts'] for c in cities),zones=sum('industrial_zone' in c['districts'] for c in cities),
     pop=sum(c['pop'] for c in cities),held=sum(q[2] for q in b['builders']))
  tiles=locations;prior={tuple(c['pos']):c['queue'] for c in cities}
 return first,bs,census
def measure(m,end,common_start=None):
 first,bs,census=m;d={};start=common_start or 1
 births=[b for b in bs if start<b['t']<=end];entry=census[end]
 for item in ('standing','mines','farms','held','libraries','universities','campuses','hubs','zones','pop','damaged'):d[item]=entry[item]
 d['arrivals']=len(births);d['charges']=sum(b['ch'] for b in births);d['large']=sum(b['ch']>=5 for b in births)
 d['queue']=sum(b['queued'] for b in births);d['queue_charges']=sum(b['ch'] for b in births if b['queued'])
 d['on_card']=sum(b['serf'] or b['public'] for b in births)
 d['queue_on_card']=sum(b['serf'] or b['public'] for b in births if b['queued'])
 for p in ('serfdom','natural_philosophy','urban_planning','colonization'):
  d[p+'_turns']=sum(p in b['policies'] for t,b in census.items() if start<t<=end)
 return d
def diffs(xy,detail=False):
 keys=set.union(*(set(x)|set(y) for x,y in xy));d={}
 for k in keys:
  v=[(x[k],y[k]) for x,y in xy if k in x and k in y]
  if not v:continue
  d[k]=dict(baseline=st.fmean(x for x,y in v),test=st.fmean(y for x,y in v),sum_base=sum(x for x,y in v),sum_test=sum(y for x,y in v),earlier=sum(y<x for x,y in v),later=sum(y>x for x,y in v),**summary([y-x for x,y in v]))
 return d
def process(n,label):
 root=LAB/'observe'/n;cases=[]
 for p in sorted((root/'base').glob('*.jsonl')):
  q=LAB/'research'/n/label/'boards'/p.name
  if not q.exists():continue
  a,b=marks(p),marks(q);cases.append((p.name,a,b))
 matched=[(a,b) for _,a,b in cases];result={}
 if not matched:return
 result['milestones']=diffs([(a[0],b[0]) for a,b in matched])
 earlier=[(a,b) for a,b in matched if a[0].get('feudalism',0)>b[0].get('feudalism',9999)]
 print(n,'paired',len(cases),'earlier Feudalism by completion',len(earlier))
 for t in (60,80,100,125):
  for lab,cohort in [('all',matched),('earlier',earlier)]:
   rows=[(measure(a,t),measure(b,t)) for a,b in cohort if t in a[2] and t in b[2]]
   if not rows:continue
   r=diffs(rows);result[str(t)+'_'+lab]=r
   if t in (80,100) and lab=='all':
    print(t,'n',len(rows),'builders/extra-large/queued/card/charges',*(f"{r[k]['sum_base']}->{r[k]['sum_test']}" for k in ('arrivals','large','queue','on_card','charges')),'mean change',*(k+f" {r[k]['mean']:+.2f} ±{r[k]['se']:.2f}" for k in ('standing','mines','universities','serfdom_turns')))
 rows=[(measure(a,a[0]['feudalism'],a[0]['defensive_tactics']),measure(b,a[0]['feudalism'],a[0]['defensive_tactics'])) for a,b in earlier if 'defensive_tactics' in a[0] and a[0]['feudalism'] in b[2]]
 if rows:result['original_gap']=diffs(rows)
 (LAB/'research'/n/label/'economy.json').write_text(json.dumps(result,indent=1)+'\n')
if __name__=='__main__':
 for x in sys.argv[2:]:process(x,sys.argv[1])
