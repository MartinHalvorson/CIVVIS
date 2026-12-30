"""Repeat paired replays using native instruction counters on cases that exercise the new ordering."""
import replay,json,gzip,math,types,subprocess as sp
from pathlib import Path
from speed_ab import read_counts
from pairs import LAB,summary,digest
out=LAB/'cost';out.mkdir(exist_ok=True)
cases=json.load(open('cases.json'))
keys=sorted([k for k,r in cases.items()if all((LAB/'history'/(k+'-'+s+'.json.gz')).exists() for s in ('old','new'))])
panel=out/'panel.json'
if not panel.exists():
 assert len(keys)>=16
 panel.write_text(json.dumps(keys[:16]))
rows=[]
for i,k in enumerate(json.load(panel.open())):
 pair={};hist=[]
 for arm in (['old','new'] if i%2==0 else ['new','old']):
  log=Path(cases[k]['file']); binary=LAB/('orders-'+arm)
  control=json.load(gzip.open(LAB/'history'/(k+'-'+arm+'.json.gz')))
  hist.append(control['decisions'])
  assert digest(binary)==control['hash']and digest(log)==control['tape']
  counter=out/f'{k}-{arm}.time'
  def read(cmd,**kw):
   assert cmd[0]==str(binary)
   return sp.Popen(['/usr/bin/time','-l','-o',str(counter),*cmd],**kw)
  replay.live.subprocess=types.SimpleNamespace(Popen=read,PIPE=sp.PIPE)
  v=replay.live.replay(binary,log,last_turn=1000)
  assert not v['trouble']and v['decisions']==control['decisions']
  pair[arm]=read_counts(counter.read_text())
 rows.append(dict(tag=k,different=hist[0]!=hist[1],pair=pair,**{field:100*math.log(pair['new'][field]/pair['old'][field])for field in ('cycles','instructions')}))
 print(i,k,rows[-1]['different'],round(rows[-1]['instructions'],4),flush=True)
print('changed',sum(v['different'] for v in rows))
for f in ['instructions','cycles']:print(f,summary([v[f]for v in rows]))
json.dump(rows,(out/'counts.json').open('w'),indent=1)
