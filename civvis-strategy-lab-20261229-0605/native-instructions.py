"""Repeat the recorded decisions under macOS time, keeping the exact controller binaries and validating every order."""
from pairs import LAB,digest,summary
from speed_ab import read_counts
from pathlib import Path
import live_decisions as ld
import subprocess as sp,json,math,os,sys,types
label=sys.argv[1]
def read(p):return json.loads(p.read_text())
folder=LAB/'history-replay'/label
proven=read(folder/'comparison.json')
logs=LAB/('plots-logs' if label in ['plot','bundle'] else 'history-replay')
rank=sorted([p.name[:-7] for p in folder.glob('*-0.json')])
assert len(rank)==proven['games']
changed={r['tag']for r in proven['diffs']}
out=LAB/'native-counters'/label;out.mkdir(exist_ok=True,parents=True)
measurements=[]
for j,tag in enumerate(rank):
 if os.getenv('LIMIT')and j>=int(os.getenv('LIMIT')):break
 pair={}
 for i in ([1,0]if j%2==0 else [0,1]):
  df=folder/f'{tag}-{i}.json';src=read(df);q=src['inputs']
  log=logs/(q['lane']+'--'+tag+'.gz')
  binary=(LAB/(label+'-pre')/'target/ci/civvis_orders' if not i else LAB/'tested-bins'/label/'civvis_orders')
  if not binary.is_file():binary=LAB/'tested-bins'/(label+'-base')/'civvis_orders'
  assert digest(binary)==q['exe'] and digest(log)==q['sha256'] and q['forces']==ld.live_genes(q['lane'])
  dst=out/df.name;timefile=dst.with_suffix('.time')
  if not dst.exists():
   def timed(cmd,**kw):
    assert cmd[0]==str(binary)
    return sp.Popen(['/usr/bin/time','-l','-o',str(timefile),*cmd],**kw)
   ld.subprocess=types.SimpleNamespace(Popen=timed,PIPE=sp.PIPE)
   game=ld.replay(binary,log,last_turn=74 if label=='plot'else 1000)
   actual=json.loads(json.dumps(game))
   assert not game['trouble']and actual==src['game'],(tag,i,game['trouble'])
   dst.write_text(json.dumps(dict(inputs=q,results=digest(df),command='/usr/bin/time -l',metrics=read_counts(timefile.read_text())))+'\n')
  check=read(dst)
  assert check['inputs']==q and check['results']==digest(df)and check['metrics']==read_counts(timefile.read_text())
  pair[i]=check['metrics']
  assert pair[i]['instructions']>0
 measurements.append(dict(tag=tag,changed=tag in changed,counters=pair,**{k:100*math.log(pair[1][k]/pair[0][k])for k in ['cycles','instructions']}))
 if (j+1)%20==0:print(j+1,'recordings checked')
for name,r in [('same',[v for v in measurements if not v['changed']]),('different',[v for v in measurements if v['changed']]),('all',measurements)]:
 for k in ('instructions','cycles'):
  if len(r)<2:continue
  a=summary([v[k]for v in r]);print(name,k,len(r),'%+.4f ±%.4f'%(a['mean'],a['se']))
if len(measurements)==len(rank):(out/'paired.json').write_text(json.dumps(measurements,indent=1)+'\n')
