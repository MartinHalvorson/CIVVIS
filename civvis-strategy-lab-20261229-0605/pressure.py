import json,collections as C,os,pathlib,statistics as st
l=pathlib.Path(os.environ['LAB']);rows=[]
for n in ['feudal-unassisted','feudal-pilot']:
 a={g['seed']:g for g in map(json.loads,(l/n/'arm_baseline.jsonl').open()) if g.get('kind')=='game'}
 losses=[];totals=[]
 for p in sorted((l/'observe'/n/'base').glob('*.jsonl')):
  b=list(map(json.loads,p.open()));s=b[0]['seed'];x=a[s];marks=[];observed={}
  for v,w in zip(b,b[1:]):
   if v['turn']>=100: break
   for c in v['cities']:
    now=v['turn'];xy=c['pos'];key=tuple(xy);hist=observed.setdefault(key,[]);hist.append((now,c))
    if any(d['pos']==xy for d in w['cities']):continue
    recovered=next((z['turn'] for z in b if z['turn']>now and any(d['pos']==xy for d in z['cities'])),None)
    first_walls=next((t for t,z in hist if 'walls' in z['buildings']),None)
    head=c['queue'] or {}
    since=next((now+1-t for t in reversed(x['war_starts']) if t<=now+1),None)
    r=dict(seed=s,group=n,seat=x['seat'],civ=x['civ'],turn=now+1,pos=xy,pop=c['pop'],age=now+1-hist[0][0],walls='walls' in c['buildings'],medieval='medieval_walls' in c['buildings'],first_walls=first_walls,war_age=since,head=head,recovered=recovered,underway=any(z['queue']=={'building':'walls'} for t,z in hist[-10:]))
    losses.append(r);marks.append(r)
  totals.append(dict(seed=s,x=x['cities_lost_100'],n=len(marks)))
 print(n,'origins held abroad',sum(r['x']>0 for r in totals),'games',sum(r['x'] for r in totals),'cities')
 print('positions left our control',sum(r['n']>0 for r in totals),'games',len(losses),'losses',sum(r['walls'] for r in losses),'had walls',sum((r['recovered']or 1001)<=100 for r in losses),'returned before T100')
 print('first loss per seed',end=' ')
 first=[next(r for r in losses if r['seed']==g['seed']) for g in totals if g['n']]
 print('T',st.median(r['turn'] for r in first),'had walls',sum(r['walls'] for r in first),'new under 10t',sum(r['age']<=10 for r in first),'within 5t last war started',sum((r['war_age'] if r['war_age']!=None else 99)<=5 for r in first))
 print(C.Counter(next(iter(r['head'].values()),'idle') for r in first))
 rows.extend(losses)
(l/'lost-positions.json').write_text(json.dumps(rows,indent=1))
