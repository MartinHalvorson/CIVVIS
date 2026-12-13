import os,sys
from pathlib import Path
d=Path(os.environ['D'])/'evidence'
sys.path.insert(0,str(d))
import paths, victory_gene_recovery as v
stage=sys.argv[1]
if stage in ('bridge','confirm','transfer'):
 assert (Path(os.environ['D'])/'refresh'/(Path(os.environ['D'])/'fresh-id').read_text().strip()/'registration.json').is_file()
for lane in ['science','culture']:
 x=d/'paired'/stage/lane
 b=v.read(x/'base.jsonl')
 print(lane,len(b))
 counts=[]
 for g in sorted(x.glob("*.jsonl")):
  if g.stem=='base':continue
  t=v.read(g)
  p=v.compare(b,t)
  o=p['outcomes']
  m=p['metrics']
  metrics=(['cities_100','pop_100','campuses_100','production_100','science_100','techs_150','landing_capped']if lane=='science'else['cities_100','pop_100','theaters_100','culture_100','faith_150','tourism_150','tourist_pct_at_decision'])
  counts.append((o['won_'+lane]['gained'],o['won_'+lane]['lost']))
  if len(sys.argv)>2 and g.stem not in sys.argv[2:]:continue
  print(g.stem, ' '.join('%d>%d'%(f['base'],f['trial'])for k,f in o.items()),' '.join('%+.2f'%m[k]['delta']if k in m else '-' for k in metrics),paths.same(b,t))
  if 'ALL' in sys.argv:
   for k,f in o.items():
    print(k, f['base'],f['trial'],f['gained'],f['lost'],'p',round(f['exact_p'],6),'pp',round(f['delta_pp'],3),'lo,hi',*[round(x,3) for x in f['conservative_ci95_pp']])
   for k in metrics:
    if k not in m: continue
    f=m[k]
    print(k,f['n'],*[round(f[i],2) for i in ['base','trial','delta']],*[round(x,2)for x in f['ci95']])
 print('Better, equal, worse',*[sum((a>b)-(a<b)==j for a,b in counts)for j in (1,0,-1)])
