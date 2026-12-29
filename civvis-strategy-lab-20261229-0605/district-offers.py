from pathlib import Path
import os,json,collections as C,statistics as s
lab=Path(os.environ['LAB'])
types='CAMPUS THEATER HOLY_SITE HARBOR COMMERCIAL_HUB INDUSTRIAL_ZONE ENCAMPMENT ENTERTAINMENT_COMPLEX'.split()
offers=[];discount=[];windows=0;cities=0
for f in sorted((lab/'replay').glob('*/events.jsonl')):
 prev=-1
 with f.open('rb') as stream:
  for line in stream:
   if b'"kind":"state"' not in line and b'"kind": "state"' not in line:continue
   v=json.loads(line);t=v.get('turn')
   if v.get('kind')!='state' or t==prev:continue
   prev=t
   if t>150:break
   if t<25:continue
   windows+=1
   for c in v['cities']:
    cities+=1
    group={}
    for r in c.get('buildable',[]):
     k=r['t'].removeprefix('DISTRICT_')
     if k not in types:continue
     z=dict(tag=f.parent.name,turn=t,id=c['id'],name=c['name'],pop=c['pop'],prod=c['production'],family=k,cost=r.get('c'),turns=r.get('p'),invested=r.get('pr'),ongoing=c.get('producing'),pinned=any(d['type']==r['t'] for d in c['districts']))
     offers.append(z)
     if z['cost'] and not z['pinned'] and not z['invested']:group[k]=z
    if len(group)<2:continue
    lo=min(group.values(),key=lambda z:z['cost']);hi=max(group.values(),key=lambda z:z['cost'])
    if lo['cost']<=0.65*hi['cost'] and hi['cost']>35:discount.append([lo,hi])
for name,data in [('district-offers',offers),('district-discounts',discount)]:
 (lab/(name+'.json')).write_text(json.dumps(data))
print(windows,cities,len(offers),sum(x['turns']==None for x in offers),sum((x['turns'] or 0)<=0 for x in offers),'distinct price',len(discount))
for k in types:
 rows=[r for r in offers if r['family']==k and (r['cost'] or 0)>0]
 if not rows:continue
 print(k,len(rows),'no estimate',sum(not r['turns'] for r in rows),'median',s.median(r['cost'] for r in rows),'15 turns budget',sum(27/max(.5,r['prod'])<=15 and r['turns'] and r['turns']>15 or 0 for r in rows))
