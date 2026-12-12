from package_study import *
import math
def gather():
 base=read(d/'batches.json')
 masks=[];families=[];rows=[];targets=[]
 for index,b in enumerate(base+[None],1):
  p=Path('docs/gene_screens')/b['p'] if b else d/'7048.json'
  j=read(p)
  stage=b['r'] if b else 'later'
  if b:assert b['games']==j['games'] and j['profile']['build']['commit']==b['gid']
  e=j['endings'];n=j['games']
  rows.append(dict(batch=index,era=stage,games=n,**{k:e['lanes'][k]for k in ['domestic_mean','tourists_mean','rival_tourists_mean']}))
  for mask,g in e.get('by_mask_target',{}).items():
   if 'genes_by_mask' in j:
    assert sum(x['seats']for x in g.values())==6*j['genes_by_mask'][mask]['games']
   assert sum(x['seats']for q in e['by_mask_target'].values()for x in q.values())==6*n
   for lane,x in g.items():
    targets.append(dict(batch=index,mask=mask,lane=lane,seats=x['seats'],wins=x['wins'],**{k:x['won_by'].get(k,0)for k in ('science','culture','diplomatic','religious','score','domination')}))
  if stage=='old':continue
  for f in j['families']:
   cells={q['label']:q for q in f['cells']}
   for c in f['contrasts']:
    if c['win_delta_pp']==None or not c['win_se_pp']:continue
    x,y=[cells[c[k]] for k in ['a','b']]
    assert abs((y['win']-x['win'])*100-c['win_delta_pp'])<1e-5
    families.append(dict(batch=index,base=f['base'],a=c['a'],b=c['b'],n_a=x['seats'],n_b=y['seats'],win_a=x['win'],win_b=y['win'],delta=c['win_delta_pp'],se=c['win_se_pp']))
  for mask,v in (j.get('genes_by_mask') or {}).items():
   for g in v['genes']:
    masks.append(dict(batch=index,mask=mask,tag=g['tag'],games=v['games'],n_on=g['n_on'],n_off=g['n_off'],delta=g['win_delta_pp'],se=g['win_se_pp']))
  print(index,stage,len(families),len(masks),flush=True)
 dump_csv(out/'families.csv',families)
 dump_csv(out/'masks.csv',masks)
 dump_csv(out/'tourists.csv',rows)
 dump_csv(out/'targets.csv',targets)
if __name__=='__main__':gather()
