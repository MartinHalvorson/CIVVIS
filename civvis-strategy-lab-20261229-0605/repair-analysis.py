from pairs import LAB,summary
import json,sys,statistics as S,collections as C
def read(p):return json.loads(p.read_text())
labels=['repair-whole','repair-science','repair-unassisted']
def summarize(samples):
 good=[s for s in samples if s['why']=='observed']
 both=[s for s in good if all(isinstance(t,int) for t in s['elapsed'])]
 complete=[s for s in both if max(s['elapsed'])<=10]
 out=dict(episodes=len(samples),qualified=len(good),clear=len(both),both=len(complete),unknown=len(samples)-len(good),ends_or_lost=len(good)-len(both))
 for code,ss in [('truncated',both),('closed',complete)]:
  pairs=[z['elapsed']for z in ss]
  if not pairs:continue
  mu=summary([b-a for a,b in pairs]);out[code]=dict(n=len(pairs),base=S.mean(a for a,b in pairs),test=S.mean(b for a,b in pairs),mean=mu['mean'],se=mu['se'],faster=sum(a>b for a,b in pairs),slower=sum(a<b for a,b in pairs),same=sum(a==b for a,b in pairs))
 return out
def select(label,extra):
 d=read(LAB/(label+('-extra'if extra else '')+'-waits.json'))
 assert len(d['sample'])==(d['opportunities']-12 if extra else 12)
 for r in d['sample']:
  cache=LAB/'measured-boards'/label
  for arm in ['base','test']:
   here=cache/(str(r['seed'])+'-'+arm)
   (info,)=here.glob('*json')
   m=read(info);assert m['reproduced'] and m['seed']==r['seed']
 return d['sample']
out={};primary=[];supplement=[]
for s in labels:
 if not(LAB/(s+'-waits.json')).exists():continue
 sample=select(s,False);out[s]=summarize(sample);primary+=sample
 if (LAB/(s+'-extra-waits.json')).exists():supplement+=select(s,True)
out['primary']=summarize(primary);out['supplemental']=summarize(supplement)
all_cases=primary+supplement;out['all']=summarize(all_cases)
assert len(set(s['seed']for s in all_cases))==len(all_cases)
for k in ['primary','supplemental','all']:
 a=out[k]
 print(k,a['episodes'],a['clear'],a['both'],a['unknown'],a['ends_or_lost'],a.get('truncated'))
print('faster/slower',[(q['seed'],q['t'],q['resource'],q['elapsed'])for q in all_cases if 'elapsed'in q and q['elapsed'][0]!=q['elapsed'][1]])
if len(all_cases)==53:(LAB/'repair-episodes.json').write_text(json.dumps(out,indent=1)+'\n')
