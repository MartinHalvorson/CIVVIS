"""Compare both controllers through turn 60. Require unchanged advice outside the tested civilizations."""
import hashlib,json,math,os,resource,subprocess as sp,time,types
from pathlib import Path
from pairs import LAB,digest,summary
from speed_ab import read_counts
import live_decisions as ld
def read(p):return json.loads(p.read_text())
def cpu():
 u=resource.getrusage(resource.RUSAGE_CHILDREN);return u.ru_utime+u.ru_stime
out=LAB/'native-counters'/('uu-'+os.environ['ORDER']);out.mkdir(exist_ok=True)
host=LAB/'uu-host'
cases=[(q['tag'],q['lane'],q['opening'],host,'unique')for q in read(host/'manifest.json')]
cases.extend((k,v['lane'],v['source'],LAB/'plots-logs','ordinary') for k,v in sorted(read(LAB/'plots-logs/cases.json').items()) if v['label']=='study')
assert len(cases)==48==len(set(q[0]for q in cases))
bins=[LAB/'uu-pre/target/ci/civvis_orders',LAB/'tested-bins/uu/civvis_orders']
seen=[]
for j,(tag,lane,h,folder,group)in enumerate(cases):
 name=folder/(lane+'--'+tag+'.gz')
 assert digest(name)==h
 if group!='unique':continue
 versions={}
 for i in ([1,0]if j%2==int(os.environ["ORDER"]) else [0,1]):
  binary=bins[i]
  if not binary.exists():binary=LAB/'tested-bins/uu-base/civvis_orders';assert not i
  dst=out/f'{tag}-{i}.json';timer=dst.with_suffix('.time')
  source=dict(file=h,lane=lane,flags=sorted(ld.live_genes(lane)),exe=digest(binary))
  if not dst.exists():
   def timed(cmd,**kw):
    assert cmd[0]==str(binary)
    return sp.Popen(['/usr/bin/time','-l','-o',str(timer),*cmd],**kw)
   ld.subprocess=types.SimpleNamespace(Popen=timed,PIPE=sp.PIPE)
   t0=time.monotonic();c0=cpu()
   game=ld.replay(binary,name,last_turn=60)
   wall=time.monotonic()-t0;spent=cpu()-c0
   assert not game['trouble']
   dst.write_text(json.dumps(dict(source=source,result=game,wall=wall,cpu=spent,**read_counts(timer.read_text())))+'\n')
  data=read(dst);assert data['source']==source and not data['result']['trouble']
  if group=='unique':
   old=read(host/'finish'/dst.name);assert old['source']==data['source'] and old['result']==data['result']
  for k,v in read_counts(timer.read_text()).items():assert v==data[k]
  versions[i]=data
 n=len(versions[0]['result']['decisions']);assert n
 changed=sum(a!=b for a,b in zip(*(v['result']['decisions']for v in versions.values()),strict=True))
 if group=='ordinary':assert not changed,(tag,changed)
 else:assert changed
 seen.append(dict(group=group,tag=tag,n=n,changed=changed,**{k:100*math.log(versions[1][k]/versions[0][k])for k in ('cpu','wall','cycles','instructions')}))
 if (j+1)%8==0:print('Confirmed',j+1,'of',len(cases),'tapes',flush=True)
(out/'paired.json').write_text(json.dumps(seen,indent=1)+'\n')
for group in ['unique']:
 s=[r for r in seen if r['group']==group]
 print(group,len(s),sum(r['n']for r in s),'changed',sum(r['changed']for r in s))
 for k in ('cpu','wall','cycles','instructions'):
  m=summary([r[k]for r in s]);print(k,'%+.4f ± %.4f'%(m['mean'],m['se']))
