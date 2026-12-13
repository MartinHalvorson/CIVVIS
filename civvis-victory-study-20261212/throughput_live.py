"""Count finished records, using only block metadata and line counts."""
from pathlib import Path
import os,json,statistics,time
from datetime import datetime,timezone
from collections import defaultdict
d,c=[Path(os.environ[x])for x in ['D','C']]
def nlines(p):
 with p.open('rb')as q:return sum(1 for l in q if l.endswith(b'\n'))
def sizes():
 now=time.time()
 dur=defaultdict(list)
 for root,stage in ((d,'pilot'),(c,'transfer'),(c,'confirm'),(c,'removed')):
  n={'pilot':(35*48,37*48),'transfer':(384,512),'removed':(272,272),'confirm':(288,288)}[stage]
  if stage=='confirm' and (c/stage/'protocol.json').exists():
   n=(json.loads((c/stage/'protocol.json').read_bytes())['design']['n']*3,)*2
  counts=[]
  for lane,m in zip(['science','culture'],n):
   folder=root/stage/lane
   num=sum(nlines(q) for q in folder.glob("*.jsonl"))
   if stage=='pilot':
    m=len(list((d/'flag-audit.json').parent.joinpath('pilot',lane).glob('*.jsonl')))*48
   counts.append(f"{lane[0]} {num}/{m}")
   for q in folder.glob('*.cpu'):
    if q.stat().st_mtime < max(now-1200,1797098510): continue
    rec=json.loads(q.read_text().strip().splitlines()[-1])
    if rec['wall']>3000:continue
    k=len(rec['seeds'])
    dur[lane].append((rec['wall']*rec['jobs']/k,rec['seconds']/k))
  print(stage,' '.join(counts))
 for lane,records in dur.items():
  s=sorted(records)
  print(lane,len(records),'recent p25-50-75 worker sec', *(round(s[int(q*len(s))][0],1)for q in (.25,.5,.75)),'cpu',round(statistics.median(r[1] for r in s),1))
if __name__=='__main__':sizes()
