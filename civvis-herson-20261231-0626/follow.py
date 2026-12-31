"""Compare a flagged first board to its recorded future, never to the replay's proposals."""
import csv,collections,sys,json
from fuel import *
def ident(c):
 return (c['id'],c['x'],c['y'])
def dark(c):
 return ('BUILDING_RESEARCH_LAB'in c['buildings'] and 'BUILDING_RESEARCH_LAB'not in c['pillaged_buildings'] and not c['power']['fully_powered']
         and any(d.get('complete') and not d.get('pillaged')and d['type']in campus for d in c.get('districts',[])))
def spots(s):
 return [(d['x'],d['y'])for c in s['cities'] if 'BUILDING_COAL_POWER_PLANT'in c['buildings']and 'BUILDING_COAL_POWER_PLANT'not in c['pillaged_buildings']
         for d in c.get('districts',[])if d.get('complete')and not d.get('pillaged')and d['type']in ('DISTRICT_INDUSTRIAL_ZONE','DISTRICT_HANSA','DISTRICT_OPPIDUM')]
def exposed(s):return {ident(c)for c in s['cities']if dark(c)and any(within(ident(c)[1:],plant)for plant in spots(s))}
def readcase(q,starts):
 st={}
 include={t+dt for t in starts for dt in (0,1,2,3,5)}
 for l in gzip.open(q['file']):
  if b'"kind": "state"'not in l or b'"frame": 0,'not in l:continue
  v=json.loads(l)
  t=v['turn']
  if v.get('terminal_snapshot')or t in st or t not in include:continue
  st[t]=v
 for t in starts:
  s=st[t];base=next(grid(s,q,t))
  assert flag(base)and base['quote']>=10
  ids=exposed(s)
  assert len(ids)>=2
  item=dict(tag=q['tag'],t=t,base=len(ids),stock=base['coal'],rate=base['rate'],gross=base['gross'],short=base['net'])
  for dt in [1,2,3,5]:
   if t+dt in st:
    future=st[t+dt]
    off={ident(c)for c in future['cities']if dark(c)}
    item['same'+str(dt)]=len(ids&off)
    item['coal'+str(dt)]=future['strategic_resources'].get('RESOURCE_COAL',0)
  yield item
for g in sys.argv[1:]:
 by=collections.defaultdict(list)
 for x in csv.DictReader(open('fuel-'+g+'.csv')):
  row={k:(k=='tag'and v or float(v))for k,v in x.items()}
  if flag(row)and row['quote']>=10:by[x['tag']].append(int(x['t']))
 rows=[r for q in group(g)if q['tag']in by for r in readcase(q,by[q['tag']])]
 assert len(rows)==sum(map(len,by.values()))
 write_csv('follow-'+g,rows)
 print(g,len(rows))
