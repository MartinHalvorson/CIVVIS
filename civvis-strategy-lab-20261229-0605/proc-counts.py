"""Summarize passive instruction counters, preserving sets of identical games."""
from pairs import LAB,digest,summary
from speed_ab import read_counts
from pathlib import Path
import os,sys,math,statistics as st,json
def read(p):return json.loads(p.read_text())
def numbers(z):
 if len(z)<2:return str([round(q,4)for q in z])
 t=summary(z)
 return f"{len(z)} blocks {t['mean']:+.4f}±{t['se']:.4f}"
def proc(label):
 d=LAB/label;proof=read(d/'proof.json');m=read(d/'manifest.json');n=m['n'];a=[]
 for i in range(0,len(proof),16):
  vals={};block=proof[i:i+16];aa={z['seed']:z for z in block}
  for mode in ['base','test']:
   p=d/f'{mode}-{i:03}.jsonl'
   assert digest(p)==p.with_suffix('.sha256').read_text().strip()
   if not p.with_suffix('.measured').is_file():continue
   assert read(p.with_suffix('.measured'))==['/usr/bin/time','-l',*read(p.with_suffix('.cmd'))]
   count=read_counts(p.with_suffix('.log').read_text())
   r={k['seed']:k for k in map(json.loads,p.open()) if k['kind']=='game'}
   assert set(aa)==set(r)
   vals[mode]=dict(turns=sum(x['turn'] for x in r.values()),**count)
  if not vals:continue
  changed=[x['seed'] for x in block if not x['journals_equal'] or x['changes']]
  def ratio(k):return 100*math.log(vals['test'][k]/vals['base'][k])
  a.append(dict(idx=i,changes=changed,**vals,**{k:ratio(k) for k in ['cycles','instructions','turns']}))
 if not a:return
 for k in ['instructions','cycles']:
  print(label,k,'identical play',numbers([v[k] for v in a if not v['changes']]),'all /turn',numbers([v[k]-v['turns'] for v in a]))
 (d/'counters.json').write_text(json.dumps(a,indent=1)+'\n')
for label in sys.argv[1:]:proc(label)
