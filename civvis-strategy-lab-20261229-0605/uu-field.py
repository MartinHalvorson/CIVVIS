"""Check the actual unit population on a balanced, fixed sample. 16 original pairs."""
from watch_source import LAB,play,read,digest,analyze
from pairs import summary
from collections import Counter
import statistics as st,json
allrows=[]
for profile in ['unassisted','whole']:
 for civ,unit in [('Maya','hulche'),('Nubia','pitati_archer')]:
  label=f'uu-{profile}-{civ}-1'
  c=read(LAB/label/'claims.json')
  for x in sorted(c,key=lambda x:x['seed'])[:4]:
   seed=x['seed'];first=x['new'][0]['t'];modes=['base','test']
   v={a:play(label,a,seed)for a in modes[::1 if seed%2==0 else -1]};obs={}
   for a,u in v.items():
    assert all(t in u for t in range(20,61))
    assert all(r['seat']==x['seat']and r['seed']==seed for r in u.values())
    assert all(not any(q[1]=='archer'for q in r['shooters'])for r in u.values())
    day=lambda t:[q[0]for q in u[t]['shooters']if q[1]==unit]
    baseline=set(day(first))
    held=lambda t:len(u[t]['shooters'])
    obs[a]=dict(at_claim=held(first),first=next((t for t in range(20,61)if day(t)),61),
      additional=next((t-first for t in range(first+1,61) if set(day(t))-baseline),61-first),
      field40=len(day(40)),field60=len(day(60)),all40=held(40),all60=held(60),unit_turns=sum(len(day(t))for t in range(20,61)))
   assert all(v['base'][t]==v['test'][t]for t in range(20,first+1)),(seed,first)
   q=dict(seed=seed,game=label,civ=civ,fire=first,**obs)
   allrows.append(q)
   print(label,seed,first,*(str((a,o['additional'],o['field40'],o['field60']))for a,o in obs.items()),flush=True)
assert len(allrows)==16
for key in allrows[0]['base']:
 xy=[(a['base'][key],a['test'][key])for a in allrows]
 print(key,st.mean(x for x,y in xy),st.mean(y for x,y in xy),Counter('more'if y>x else 'less'if y<x else 'same'for x,y in xy),summary([y-x for x,y in xy]))
(LAB/'uu-field.json').write_text(json.dumps(allrows,indent=1)+'\n')
