from pathlib import Path
import os,sys,time
from collections import defaultdict
import json,statistics as st
d=Path(os.environ["D"])
def lines(q):return len(q.read_bytes().splitlines())if q.exists()else 0
def spent(group):
 chunks=[]
 for p in sorted(group,key=lambda q:q.stat().st_mtime,reverse=True):
  for raw in reversed(p.read_text().splitlines()):
   z=json.loads(raw);n=len(z['seeds'])
   if n<=2:continue
   chunks.append((z['seconds']/n,z['wall']*z['jobs']/n))
 return chunks
def measure(sets):
 costs=spent(sets)
 if not costs:return None
 cpu,wall=zip(*costs[:12])
 return round(st.median(cpu),2),round(st.median(wall)),round(st.median([w/c for c,w in costs[:9]]),1)
for lane in ['science','culture']:
 print(lane,'cpu,wall/worker,ratio',measure((d/'pilot'/lane).glob('*.cpu')))
groups={'cohort':(240,[p for s in ['allOpen','religiousOpen'] for p in (d/s).glob('*/*.jsonl')]),'pinned':(204,list((d/'legacy').glob('replication*/pinned/*.jsonl'))),'saved':(204,list((d/'legacy').glob('replication*/saved/*.jsonl'))),'18':(116,list((d/'legacy').glob('replication*/modern/without18.jsonl'))+[d/'legacy/replication2/modern/deployed.jsonl']),'legacy':(468,[p for p in (d/'legacy').glob('replication*/*/*.jsonl')if p.parent.name in ['old','modern'] and not p.stem.startswith('subset18-') and p.stem!='without18' and not(p.stem=='deployed'and p.parent.parent.name=='replication2')])}
for k,(size,files)in groups.items():
 print(k, sum(map(lines,files)), '/',size,measure([p.with_suffix('.cpu')for p in files if p.with_suffix('.cpu').is_file()]))
for group in ['split','veto','window','lane-restore','engineer']:
 x=[q.split() for q in (d/(group+'.log')).read_text().splitlines() if ' launch ' in q]
 print(group,sum(lines(d/'pilot'/l/(label+'.jsonl'))for l,label in set((q[2],q[3])for q in x)), 'done since start',x[-1][0].split('T')[-1])
