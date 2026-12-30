"""Compare original order vectors. The stock live_decisions.orders_of sorts, hiding the change being tested."""
from pathlib import Path
from pairs import digest,LAB
from rounds import run
import live_decisions as live
import json,sys,collections as C,gzip,resource,time
def order(o):return [o.get(k) for k in ('kind','verb','subject','x','y')]
live.orders_of=lambda answer:[order(o) for o in answer.get('orders') or []]
def bag(orders):return C.Counter(map(tuple,orders))
def lux(o):return o[0]=='buy' and (o[1] or '').split(';')[0]=='LUXURY_ANY'
def replays(arms,labels):
 out=LAB/'history';out.mkdir(exist_ok=True)
 index=json.load(open(LAB/'cases.json'));cases=[(k,r)for k,r in index.items()if r['label'] in labels]
 preferred=set(d['tag']for lab in labels for d in json.load(open(LAB/(lab+'-moved.json'))))
 cases.sort(key=lambda q:(q[0] not in preferred,q[0][-7:]))
 bins={arm:LAB/('orders-'+arm) for arm in arms}
 hashes={arm:digest(b) for arm,b in bins.items()}
 for n,(k,row) in enumerate(cases):
  f=Path(row['file']);assert digest(f)==row['source']
  for arm in arms[::1 if n%2==0 else -1]:
   dst=out/(k+'-'+arm+'.json.gz')
   if dst.exists():
    x=json.load(gzip.open(dst))
    assert x['hash']==hashes[arm] and x['tape']==row['source'] and x['genes']==live.live_genes(row['lane'])
    continue
   t=time.monotonic();u=resource.getrusage(resource.RUSAGE_CHILDREN).ru_utime
   res=live.replay(bins[arm],f,last_turn=1000)
   assert not res['trouble'],(k,res['trouble'])
   res.update(hash=hashes[arm],genes=live.live_genes(row['lane']),tape=row['source'],wall=time.monotonic()-t,cpu=resource.getrusage(resource.RUSAGE_CHILDREN).ru_utime-u)
   tmp=dst.with_suffix('.part')
   with gzip.open(tmp,'wt',compresslevel=1)as h:json.dump(res,h,separators=(',',':'))
   tmp.rename(dst);print(n,k,arm,len(res['decisions']),round(res['wall'],1),flush=True)
def evaluate(labels):
 index=json.load(open(LAB/'cases.json'));out=LAB/'history';diff=[];tot=C.Counter();cost=C.defaultdict(float);cond=C.Counter()
 for k,row in index.items():
  if row['label'] not in labels:continue
  files=[out/(k+'-'+arm+'.json.gz')for arm in ('old','new')]
  if not all(p.exists() for p in files):continue
  a,b=[json.load(gzip.open(p)) for p in files]
  assert a['genes']==b['genes'] and a['tape']==b['tape']==row['source'] and a['hash']!=b['hash']
  for arm,x in [('old',a),('new',b)]:
   cost[arm]+=x['cpu']
  tot['games']+=1
  changed=[]
  for (t,f,x),(u,h,y)in zip(a['decisions'],b['decisions'],strict=True):
   assert (t,f)==(u,h)
   tot['frames']+=1;tot['orders']+=len(x);tot['asks']+=sum(map(lux,x));tot['multi']+=int(sum(map(lux,x))>1)
   if x==y:continue
   assert bag(x)==bag(y),(k,t,f,bag(x)-bag(y),bag(y)-bag(x))
   def receipt(o):return o[0] in ('order_verified','order_failed') and (o[1]or'').startswith('buy:LUXURY_ANY')
   pairs=[(z,w)for z,w in zip(x,y)if z!=w]
   assert all((lux(z)and lux(w)) or (receipt(z)and receipt(w)) for z,w in pairs),(k,t,f,pairs[:4])
   if any(receipt(z)for z,w in pairs):tot['reordered_ack_frames']+=1
   if not any(lux(z)for z,w in pairs):continue
   changed.append(dict(label=row['label'],tag=k,t=t,frame=f,prior=[o for o in x if lux(o)],after=[o for o in y if lux(o)]))
  if not changed:continue
  tot['changed_games']+=1;tot['changed_frames']+=len(changed)
  tab={(d['t'],d['frame']):d for d in changed}
  for l in gzip.open(row['file']):
   if b'"kind": "state"' not in l and b'"kind":"state"' not in l:continue
   z=json.loads(l);d=tab.get((z['turn'],z.get('frame') or 0))
   if d is None:continue
   d.update(menu={str(r['player']):r.get('tradeable_luxuries') or [] for r in z['rivals']},unpriced=[str(r['player'])for r in z['rivals'] if r.get('luxury_asks_unpriced')],old=[str(o[2])for o in d['prior']],new=[str(o[2])for o in d['after']])
  diff.extend(changed)
 run(diff)
 for d in diff:cond[d['label']]+=1
 print('EVAL',dict(tot),dict(cond),dict(cost),flush=True)
 json.dump(dict(counts=tot,by_label=cond,cpu=cost,changes=diff),open(LAB/('replays-'+'-'.join(labels)+'.json'),'w'),indent=1)
if __name__=='__main__':
 mode=sys.argv[1];labels=sys.argv[2:]
 if mode!='eval':replays(mode.split(','),labels)
 if mode=='eval' or ',' in mode:evaluate(labels)
