from pathlib import Path
import json,os,subprocess,functools,collections as C
l=Path(os.environ['LAB']);rev='d4eb0fa2d6'
@functools.cache
def newer(x):
 q=subprocess.run(['git','show',x+':src/ai/advanced/builders/native_strategic_repair.rs'],capture_output=True,env=dict(os.environ,GIT_NO_LAZY_FETCH='1'))
 return b'fn planning_strategic_repair_step(' in q.stdout if q.returncode==0 else None
agg=C.defaultdict(C.Counter);long=[];obs=[]
for c in json.load(open(l/'cohort.json')):
 r=c['game']['row'];g=r['tag'];s=c['summary'];p=l/'repair-audit'/(g+'.json')
 if not p.exists():continue
 k=set(map(newer,s['decider_revisions']));era={True:'since',False:'before',None:'unknown'}[next(iter(k))] if len(k)==1 else 'mixed'
 d=json.load(p.open());cnt=agg[era];cnt['games']+=1
 cnt['cycles']+=len(d['cycles']);cnt['moves']+=d['actions'];cnt['streaks']+=len(d['runs'])
 cnt['repair orders verified']+=sum(q for a,v,why,q in d['checks'] if a=='order_verified' and v=='REPAIR')
 cnt['repair orders failed']+=sum(q for a,v,why,q in d['checks'] if a=='order_failed' and v=='REPAIR')
 for entry in d['runs']:
  if entry['days_with']<5:continue
  cnt['long']+=1;cnt['long_adjacent_3']+=int(entry['adjacent']>=3)
  long.append(dict(**entry,era=era,tag=g,lane=r['target'],revisions=s['decider_revisions']))
 obs.append(dict(tag=g,lane=r['target'],era=era,revisions=s['decider_revisions']))
print(dict(agg))
for h in sorted([r for r in long if r['era']=='since'],key=lambda x:-x['days_with'])[:10]:print(h['tag'],h['lane'],h['resource'],h['start'],h['days_with'],h['adjacent'])
(l/'repair-history.json').write_text(json.dumps(dict(agg=agg,long=long,obs=obs),indent=1)+'\n')
