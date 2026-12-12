from package_study import *
from collections import defaultdict
import ast,time,datetime,statistics as st
def arm_lists(script):
 node=next(n for n in ast.walk(ast.parse((d/script).read_text()))if isinstance(n,ast.Assign)and any(getattr(k,'id',None)=='groups' for k in n.targets))
 return {key.value:v.func.value.value.split() for key,v in zip(node.value.keys,node.value.values)}
def stamp(hours):return time.strftime('%dT%H:%M',time.gmtime(time.time()+3600*hours))
def profile():
 lanes=['science','culture']
 sample=defaultdict(list)
 for l in lanes:
  for p in (d/'pilot'/l).glob('*.cpu'):
   for line in p.open():
    m=json.loads(line)
    if len(m['seeds'])<12:continue
    sample[l].append((p.stat().st_mtime,m['seconds']/len(m['seeds']),m['jobs']*m['wall']/len(m['seeds'])))
 rate={}
 for l in lanes:
  recent=sorted(sample[l])[-16:]
  rate[l]=st.median(v[2]for v in recent)
  print(l,'cpu/game',round(st.mean(q[1]for q in recent),1),'job wall',round(rate[l],1),len(recent),'blocks')
 all_arms=set();need=0;eta=0
 for script,j in [('pilot.py',5),('supplement.py',int((d/'supplement.jobs').read_text())),('focused.py',int((d/'focused.jobs').read_text())),('factor.py',int((d/'factor.jobs').read_text()))]:
  if (d/'pilot.jobs').is_file():j=int((d/'pilot.jobs').read_text())
  g=arm_lists(script);done=0;hours=0;total=0
  for l,names in g.items():
   for n in names:
    assert (l,n)not in all_arms
    all_arms.add((l,n))
    q=d/'pilot'/l/(n+'.jsonl')
    played=len(q.read_bytes().splitlines())if q.is_file()else 0
    done+=played;total+=48
    hours+=(48-played)*rate[l]/j/3600
  print(script,j,done,'/',total,round(hours,1),'h',stamp(hours))
  eta=max(eta,hours);need+=hours*j
 print('total',len(all_arms)*48,'jobs x hours',round(need,1))
 available=(1797146170-time.time())/3600
 print('available',round(available,2),'after all pilot',round(available-eta,2))
 for j in [12,16,18,20]:
  n=int((available-eta-1.8)*3600*j/2/sum(rate.values()))
  print(j,'slots',n,'possible pairs/lane before final 1h48')
 return eta
if __name__=='__main__':profile()
