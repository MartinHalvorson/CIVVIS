from package_study import *
from late import readpaper
import math
def gather():
 sources=[read(out/'later.json'),dict(revision=read(out/'later.json')['revision'],path='docs/gene_screens/2026-12-12-standard-continuous-39450-total-seats-20261212T043548Z-0803.json')]+(read(d/'other_studies.json')if (d/'other_studies.json').exists()else [])
 filtered=[]; arms=[]; versions=[]; seats=[]
 interest={r['tag']for r in read(d/'selection.json')}
 for idx,src in enumerate(sources):
  path=d/(src['path'][-9:-5]+'.json')
  if idx==0:path=d/'7048.json'
  assert path.is_file(),path
  study,symbols=readpaper(path)
  window=study['batch']['seed_window_played']
  if filtered:assert filtered[-1]['last']<window[0]
  desc=dict(version=idx+1,source=src['revision'],file=src['path'],sha256=full(path),first=window[0],last=window[1],
   build=study['profile']['build']['commit'],games=study['games'],cycle=study['profile']['victory_mask'])
  assert desc['cycle']==sources[0]['mask']
  m=study['genes_by_mask']
  assert sum(x['games']for x in m.values())==study['games']
  assert set(m)=={'none','diplomatic','diplomatic+religious'}
  for mode,rec in list(m.items())+[('all',study)]:
   n=rec['games']
   seen=set()
   for g in rec['genes']:
    t=g['tag']
    if t not in interest:continue
    assert t not in seen
    seen.add(t)
    assert g['n_on']+g['n_off']==n*6
    arms.append(dict(version=idx+1,mask=mode,tag=t,games=n,included=g['n_on'],diff=g['win_delta_pp'],se=g['win_se_pp']))
   if mode!='all':
    entries=study['endings']['by_mask_target'][mode]
    for lane,item in entries.items():
     seats.append(dict(version=idx+1,mask=mode,lane=lane,seats=item['seats'],wins=item['wins'],**{k:item['won_by'].get(k,0)for k in ('science','culture','domination','diplomatic','religious','score')}))
    assert sum(q['seats']for q in entries.values())==n*6
  for family in study['families']:
   cells={x['label']:x for x in family['cells']}
   for comp in family['contrasts']:
    a,b=comp['a'],comp['b']
    if a not in interest and b not in interest:continue
    if comp['win_delta_pp']is None or not comp['win_se_pp']:continue
    assert abs((cells[b]['win']-cells[a]['win'])*100-comp['win_delta_pp'])<1e-5
    versions.append(dict(version=idx+1,a=a,b=b,delta=comp['win_delta_pp'],se=comp['win_se_pp']))
  filtered.append(desc)
  print(idx+1,desc['file'][-25:],desc['games'],len(seen),flush=True)
 for key,values in [('sources',filtered),('versions',versions),('masks',arms),('seats',seats)]:dump_csv(out/'followup'/(key+'.csv'),values)
if __name__=='__main__':gather()
