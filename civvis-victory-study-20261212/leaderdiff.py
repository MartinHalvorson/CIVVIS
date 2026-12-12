from live_analysis import data
from package_study import *
from statistics import mean
from collections import Counter
sets=read(d/'flag-audit.json')
past={}
for lane in ("science","culture"):
 active=set(sets[lane]['base']['on'])
 rows=data(lane)
 wins=[r for r in rows if r['own'] and r['cohort']in ('Nov16-21','T7 pre')]
 t11=[r for r in rows if r['cohort']=='T11 restored' and r['mask'] in (('--','-R') if lane=='science' else ('--',))]
 t7=[r for r in rows if r['cohort']=='T7 pre' and r['mask'] in (('--','-R') if lane=='science' else ('--',))]
 print(lane,'earlier wins',len(wins),Counter((r['cohort'],r['mask'])for r in wins))
 common=set.intersection(*(set(r['genome']) for r in wins))
 changed=common-active
 missingfrom=[t for t in changed if all(t not in r['genome']for r in t11)]
 print('all old winners',len(common),'inactive',len(changed),'also missing restored',sorted(missingfrom))
 print('missing today only',sorted(changed-set(missingfrom)))
 print('all T7 pre present in winners',sorted(set.intersection(*(set(r['genome'])for r in t7))&common-active)[:20])
 past[lane]=dict(tags=[r['tag'] for r in wins],common=sorted(common),lost=sorted(changed),absent=sorted(missingfrom))
 for gene in (['city-target-meets-the-map','science-victory-drive-2'] if lane=='science'else ['lane-culture-spending']):
  for cell in [False,True]:
   sub=[r for r in t11 if (gene in r['genome'])==cell]
   fields=['own','science100','techs150']if lane=='science'else ['own','culture_100','cold_war145','concert155','concerts']
   print(gene,cell,len(sub),min(r['day'] for r in sub),max(r['day']for r in sub),*[round(mean(r[k]for r in sub if r.get(k)!=None),2)for k in fields])
dump_json(d/'leader-diffs.json',past)
