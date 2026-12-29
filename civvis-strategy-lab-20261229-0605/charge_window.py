from boardstats import marks,process,LAB,measure
import json,statistics as s,collections as C
for f in ['feudal-pilot','feudal-unassisted']:
 process(f); p=LAB/'observe'/f; rows=[]
 for k in (p/'base').glob('*.jsonl'):
  a,b=[marks(p/c/k.name) for c in ('base','test')]
  if not all('feudalism' in c[0] for c in (a,b)):continue
  start=b[0]['feudalism'];end=a[0]['feudalism']
  if end<=start:continue
  def info(q):
   first,units,states=q
   births=[j for j in units if start<=j['t']<end];m=[j for j in births if j['queued']]
   policy=sum(1 for t in range(start,end) if 'serfdom' in states[t]['policies'])
   plan=sum(states[t]['build_jobs'] for t in range(start,end))
   return dict(total=len(births),ch=sum(k['ch'] for k in births),ch_five=sum(k['ch']>=5 for k in births),arrivals=len(m),serf=sum(k['serf'] for k in births),postal=policy,plan=plan)
  rows.append(dict(seed=k.name,t0=start,t1=end,base=info(a),test=info(b)))
 (LAB/(f+'.gap.json')).write_text(json.dumps(rows,indent=1))
 print(f,'earlier',len(rows),sum(r['t1']-r['t0'] for r in rows),'turns')
 for mode in ('base','test'):
  print(mode,dict((k,sum(r[mode][k] for r in rows)) for k in rows[0]['base']),'no queue',sum(r[mode]['plan']==0 for r in rows))
 x=json.loads((LAB/(f+'.economy.json')).read_text())
 print('100',[(k,round(x['100_all'][k]['mean'],2),round(x['100_all'][k]['se'],2)) for k in ('charges','queue_charges','standing','natural_philosophy_turns')])
