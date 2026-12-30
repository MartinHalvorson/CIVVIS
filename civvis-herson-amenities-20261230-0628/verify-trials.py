import json,csv,collections as C,math
from pathlib import Path
seen=set();total=0
with open('paired-outcomes.csv','w')as dest:
 w=csv.writer(dest);w.writerow(['profile','rule','block','seed','seat','civilization','target','ending_off','ending_on','production_100_off','production_100_on','science_100_off','science_100_on','luxuries_100_off','luxuries_100_on','result'])
 for p in ['whole','science','unassisted']:
  folder=Path('sim-'+p); manifest=json.load(open(folder/'manifest.json')); effects=json.load(open(folder/'effects.json'));calc=C.defaultdict(C.Counter)
  def rows(fn):
   global total
   a=[];index={}
   for line in open(fn):
    x=json.loads(line)
    if x['kind']=='header':idx=x['genes'];assert len(set(idx))==len(idx);continue
    if x['kind']!='game':continue
    assert x['seed'] not in index
    x['flags']={k for k,v in zip(idx,x['genome'],strict=True)if v=='1'}
    x['at']=next(z for z in x['trace']if z['turn']==100)
    if p=='unassisted':assert x['player_target']=='science' and not x['at']['handicapped']
    index[x['seed']]=x;total+=1
   return index
  for i,b in enumerate(manifest['confirm_runs']):
   base=rows(b['baseline_jsonl']);assert len(base)==150 and not set(base)&seen;seen.update(base)
   for a in b['arms']:
    tag=a['tag'];off=rows(a['jsonl']);assert off.keys()==base.keys()
    for seed,y in base.items():
     x=off[seed]
     assert all(x[k]==y[k]for k in ['seat','civ','player_target','starting_land','difficulty'])
     assert tag not in x['flags']and x['flags']|{tag}==y['flags']
     win=lambda g:('win-'if g['win'] else 'loss-')+str(g['victory'])
     d=int(y['win'])-int(x['win'])
     calc[tag].update(dict(up=d>0,down=d<0,on=y['win'],off=x['win']))
     w.writerow([p,tag,i,seed,x['seat'],x['civ'],x['player_target'],win(x),win(y),*[a['at'][k]for k in ['production','science','luxuries']for a in [x,y]],d])
  for tag,ds in calc.items():
   assert all(v==effects[tag][k]for k,v in ds.items())
   print(p,tag,dict(ds))
assert total==2400 and len(seen)==900
print(total,'whole games;',len(seen),'distinct start seeds;',sum(1 for l in open('paired-outcomes.csv'))-1,'paired comparisons')
