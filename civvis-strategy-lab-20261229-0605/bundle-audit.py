"""Compare the integrated corrections on fixed recordings, cross-check proposals, classify first divergence and cost."""
from pairs import LAB,digest,summary
from pathlib import Path
import json,math,sys,collections as C
def read(p):return json.loads(p.read_text())
def minus(x,y):return [list(k) for k in (C.Counter(map(tuple,x))-C.Counter(map(tuple,y))).elements()]
def orders(v):return C.Counter(map(tuple,v))
def k(q):return (q['tag'],q['turn'],q['frame'],q['frame_index'])
def exam(f):return read(LAB/'history-replay'/f/'comparison.json')
data=exam('bundle');folder=LAB/'history-replay/bundle';cnt=LAB/'native-counters/bundle'
sources=read(LAB/'plots-logs/cases.json')
assert len(sources)==104==data['games']
rows=[];allchanges=[];measures=C.defaultdict(list);options={}
for i,g in enumerate(sorted(sources)):
 a,b=[read(folder/(g+f'-{j}.json'))for j in [0,1]]
 assert a['game']['game']==b['game']['game']==g and not (a['game']['trouble']or b['game']['trouble'])
 assert a['inputs']['sha256']==b['inputs']['sha256']==sources[g]['source']
 assert a['inputs']['forces']==b['inputs']['forces']
 assert a['inputs']['exe']==digest(LAB/'bundle-pre/target/ci/civvis_orders')
 assert b['inputs']['exe']==digest(LAB/'tested-bins/bundle/civvis_orders')
 diffs=[]
 for j,(l,r)in enumerate(zip(a['game']['decisions'],b['game']['decisions'],strict=True)):
  assert l[:2]==r[:2]
  if l==r:continue
  d=dict(tag=g,frame_index=j,turn=l[0],frame=l[1],old=minus(l[2],r[2]),new=minus(r[2],l[2]))
  assert k(d) not in options
  diffs.append(d);allchanges.append(d);options[k(d)]=d
 first=diffs[0]if diffs else {}
 v=dict(tag=g,group=sources[g]['label'],lane=sources[g]['lane'],n=len(a['game']['decisions']),through=l[0],changed=len(diffs),first=first)
 for m in ['cpu','wall']:
  v[m]=[a[m],b[m]]
 rows.append(v)
assert data['diffs']==allchanges and data['frames']==sum(v['n']for v in rows)
checks={}
for patch in ['plot','guard','wall','slot','repair','mach']:
 ref=exam(patch);counts=C.Counter();missing=[]
 for z in ref['diffs']:
  q=options.get(k(z));exact=q and all(orders(q[s])==orders(z[s]) for s in ['old','new'])
  partial=q and all(orders(q[s])>=orders(z[s]) for s in ['old','new'])
  typ='same'if exact else 'includes'if partial else 'different'if q else 'absent'
  counts[typ]+=1
  if not partial:missing.append(dict(single=z,combined=q))
 checks[patch]=dict(counts=dict(counts),missing=missing);print(patch,counts)
for group in ['study','holdout','all']:
 a=[v for v in rows if group=='all'or v['group']==group];start=[v['first']for v in a if v['first']]
 print(group,len(a),sum(v['n']for v in a),len(start),sum(v['changed']for v in a),'first diff old verbs',C.Counter(w[0]for v in start for w in v['old']))
if (cnt/'paired.json').exists():
 x=read(cnt/'paired.json')
 for m,r in zip(x,rows,strict=True):
  assert r['tag']==m['tag'] and bool(r['changed'])==m['changed']
  for key in ['cycles','instructions']:
   r[key]=[m['counters'][str(i)][key] for i in (0,1)]
result={}
for key in ['cpu','wall','cycles','instructions']:
 if key not in rows[0]:continue
 a=sum(v[key][0]for v in rows);b=sum(v[key][1]for v in rows)
 x=summary([100*math.log(v[key][1]/v[key][0])for v in rows]);result[key]=dict(base=a,test=b,raw_percent=100*(b/a-1),**x)
 print(key,'%+.4f ±%.4f'%(x['mean'],x['se']),'total %+.4f'%(100*(b/a-1)))
(LAB/'bundle-report.json').write_text(json.dumps(dict(rows=rows,checks=checks,metrics=result),indent=1)+'\n')
