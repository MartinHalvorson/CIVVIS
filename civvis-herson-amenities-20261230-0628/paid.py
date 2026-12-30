"""Observational outcomes of the old policy, next turn and conditional yield shifts. No attribution to the change."""
import gzip,json,collections as c,statistics as st
from pathlib import Path
rows=json.load(open('cases.json'));out=[]
for label in ['study','recent']:
 cohort=json.load(open(label+'.json'));stats=c.Counter();cost=[];changes=c.Counter()
 for r in cohort:
  paid=[d for d in r['rounds'] if d['deal_closed']]
  if not paid:continue
  first={};w=set(t for d in paid for t in [d['t'],d['t']+1])
  for line in gzip.open(rows[r['tag']]['file']):
   if b'"kind": "state"'not in line and b'"kind":"state"'not in line:continue
   z=json.loads(line);t=z['turn']
   if t not in w or t in first or z.get('terminal_snapshot'):continue
   first[t]=dict(counts=z.get('luxury_counts') or {},cities={str(y['id']):[y.get('amenities_luxuries'),y.get('happiness_yield_mult'),y.get('amenities_needed'),y.get('amenities')] for y in z['cities']})
  for d in paid:
   t=d['t'];dt=dict(tag=r['tag'],turn=t,level=label,closed=d['deal_closed'])
   stats['closed']+=len(d['deal_closed'])
   if t+1 not in first or t not in first:continue
   x=first[t];y=first[t+1];names=[];dt.update(before=x,after=y)
   for sale in d['deal_closed']:
    if not sale.get('sent'):continue
    name=sale['gave'].split(';')[0]
    stats['with_followup']+=1
    if x['counts'].get(name,0)>0:stats['already_held']+=1;continue
    if y['counts'].get(name,0)>0:
     stats['gained']+=1;names.append(name);cost.append(sale['pay'])
   dt['new']=names;out.append(dt)
   if not names:continue
   stats['gain_rounds']+=1
   if len(names)!=1 or len(d['deal_closed'])!=1 or not x['counts']:continue
   newer={k for k,v in y['counts'].items()if v>0};older={k for k,v in x['counts'].items() if v>0}
   if newer!=older|set(names) or x['cities'].keys()!=y['cities'].keys():continue
   stats['isolated']+=1;up=down=0
   for k,b in x['cities'].items():
    a=y['cities'][k]
    if None in b+a or a[2]!=b[2] or a[3]-a[0]!=b[3]-b[0]:continue
    changes[(a[0]-b[0],a[1]-b[1])]+=1
    if a[0]>b[0] and a[1]>b[1]:up+=1
    if a[0]<b[0] and a[1]<b[1]:down+=1
   stats['up_rounds']+=up>0;stats['cities_up']+=up;stats['cities_down']+=down;stats['down_rounds']+=down>0
   dt.update(up=up,down=down)
 print(label,dict(stats),'median pay',st.median(cost),'city changes',changes.most_common(9),flush=True)
json.dump(out,open('paid.json','w'),indent=1)
