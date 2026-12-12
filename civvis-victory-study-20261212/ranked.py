from package_study import *
from collections import defaultdict, Counter
import statistics as st
import live_factor_ab as ab
r=list(csv.DictReader((out/'live.csv').open()))
index={g['tag']:g for g in read(d/'cohorts.json')}
metas={q['key']:q for q in read(d/'rows.json')}
def raw(q):
 seg=index[q['tag']]['seg']
 p=d/'live'/seg[-1]
 return read(p)
def cohort(q):return q['cohort']=='T11 restored' and q['mask']in(('--','-R')if q['lane']=='science'else ('--',))
data=[q for q in r if cohort(q)]
arms={q['tag']:raw(q)for q in data}
factor='city-target-meets-the-map'
names=set((d/'block42.txt').read_text().split())
forces={q['tag']:set(arms[q['tag']]['forced']) for q in data}
switches={q['tag']:set(index[q['tag']]['genome']) for q in data}
def groupby(table,ref):
 y=set(k for k,v in table.items() if ref in v)
 words=set().union(*(s for s in table.values()))
 pos=sorted(t for t in words if {k for k,v in table.items() if t in v}==y)
 neg=sorted(t for t in words if {k for k,v in table.items() if t in v}==table.keys()-y)
 return y,pos,neg
yp,pos,neg=groupby(forces,factor)
ys,on,off=groupby(switches,factor)
print('n',len(data),'forced',len(yp),len(pos),len(neg),'seat',len(ys),len(on),len(off),'disagree',len(ys^yp),flush=True)
print('added forces',sorted(set(pos)-names),'other',sorted(names-set(pos)),'dropped',neg)
print('added switches',sorted(set(on)-names),'other',sorted(names-set(on)),'dropped',off)
print('labels', [k for k in next(iter(arms.values())) if 'arm'in k or 'treat'in k or 'gene'in k or 'lane'in k])
print('joint',Counter((len(v&names),len(switches[tag]&names))for tag,v in forces.items()))
print('T11 forced changes',[(k,len({(k in v)for v in forces.values()}))for k in pos[:2]])
for lane in ['science','culture']:
 rows=[q for q in data if q['lane']==lane]
 vals=[arms[q['tag']]for q in rows]
 runs=ab.games(vals,map_kind='6p')
 print(lane,'recorded',len(rows),'factor',len(runs),'arm on',len(set(x['tag']for x in rows)&yp))
 if len(rows)!=len(runs):
  print('absent',list({q['tag']for q in rows}-{r.key for r in runs})[:5])
 for cell in [1,2,3]:
  raw=ab.compare(runs,frozenset(yp),cell)
  print('day',cell,{k:round(v,2)if isinstance(v,float)else v for k,v in raw.items()})
dump_json(d/'ranked-groups.json',dict(forced=pos,reverse=neg,on=on,off=off))
if len(yp)>0:
 cols=[dict(tag=tag,in_block=int(tag in yp),forced_active=len(set(v)&names),reported_active=len(switches[tag]&names))for tag,v in forces.items()]
 dump_csv(out/'ranked.csv',cols)
