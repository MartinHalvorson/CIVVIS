"""Projected control and paired-run capacity, using no trial outcomes."""
from pathlib import Path
from statistics import median
import json,time,os,sys
c=Path(os.environ['C'])
d=Path(os.environ['D'])
limit=1797189502
def estimate(lane):
 counts={}
 directory=c/'confirm'/lane
 for p in directory.glob('*.jsonl'):
  counts[p.stem]=sum(1 for _ in p.open())
 timings=list(directory.glob('*.cpu'))
 if not timings:timings=list((d/'pilot'/lane).glob('*.cpu'))
 blocks=[json.loads(s)for p in sorted(timings,key=lambda p:p.stat().st_mtime,reverse=True)for s in list(reversed(p.read_text().splitlines()))][:18]
 secs=[r['jobs']*r['wall']/len(r['seeds'])for r in blocks if r['wall']<4000]
 cpu=[r['seconds']/len(r['seeds'])for r in blocks]
 if not secs:raise RuntimeError("not enough completed blocks")
 rate=median(secs)
 print(lane,'completed',counts or {},'seconds per job',round(rate,1),'process seconds',round(median(cpu),2))
 return rate,sum(counts.values())
if __name__=='__main__':
 lanes=['science','culture']
 x={l:estimate(l)for l in lanes}
 if (c/'confirm/protocol.json').exists():
  n=json.loads((c/'confirm/protocol.json').read_text())['design']['n']
  for l,(s,a) in x.items():
   print(l,'eta at 8,10,12 jobs',*[time.strftime('%dT%H:%M',time.gmtime(time.time()+(n*3-a)*s/j)) for j in (8,10,12)])
 else:
  for hours in (2.5,3,4):
   for j in (18,22,24):
    sec=limit-time.time()-3600*hours
    c0=sum(s*a for s,a in x.values())
    n=int(((j*sec)+c0)/(3*sum(s for s,a in x.values())))
    print('workers',j,'hours buffer',hours,'pairs/lane',n)
