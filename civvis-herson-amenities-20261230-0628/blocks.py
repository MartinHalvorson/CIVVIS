import sys,math,statistics as s,json
from pathlib import Path
from pairs import load_rows
for name in sys.argv[1:]:
 root=Path('sim-'+name);m=json.load(open(root/'manifest.json'));out={}
 def read(stem,file):
  h,x=load_rows(file,set((root/('genome_'+stem+'.txt')).read_text().split()),range(b['start_seed'],b['start_seed']+150))
  return x
 for b in m['confirm_runs']:
  ctrl=read('baseline',b['baseline_jsonl'])
  for a in b['arms']:
   other=read(a['tag'],a['jsonl']);stats={}
   for k in ['production','science','luxuries','amenity_balance','population','cities','culture']:
    data=[(ctrl[t]['trace'][100][k],other[t]['trace'][100][k]) for t in ctrl if 100 in ctrl[t]['trace'] and 100 in other[t]['trace']]
    d=[x-y for x,y in data]
    stats[k]=dict(n=len(d),off=s.mean(y for x,y in data),on=s.mean(x for x,y in data),delta=s.mean(d),se=s.stdev(d)/math.sqrt(len(d)))
   out.setdefault(a['tag'],[]).append(stats)
   print(a['tag'],b['start_seed'],*(f"{k} {z['delta']:+.2f}±{z['se']:.2f}" for k,z in list(stats.items())[:4]))
 (root/'block-checks.json').write_text(json.dumps(out,indent=1))
