"""Compare chronological recorded decisions through the last opening turn."""
from explain import *
from collections import Counter,defaultdict
import resource,time,csv,random,math,statistics as st
def many(label):
 work=Path('orders')/label
 work.mkdir(parents=True,exist_ok=True)
 binary=Path.cwd()/label
 summary=work/'manifest.json'
 data=json.loads(summary.read_text())if summary.exists()else {}
 digest=hashlib.sha256(binary.read_bytes()).hexdigest()
 for tag,r in sorted(cases.items(),key=lambda kv:(not kv[0].endswith('020543Z'),kv[1]['label']not in ['study','later','nubia'],kv[0])):
  key=r['tag']; sub=key.split('T')[-1][:6]
  sha=hashlib.sha256(Path(r['file']).read_bytes()).hexdigest()
  assert r.get('source',sha)==sha
  name=key
  if key in data:
   assert data[key]['tape']==sha and data[key]['build']==digest
   continue
  u=resource.getrusage(resource.RUSAGE_CHILDREN).ru_utime;t=time.monotonic()
  replay(binary,work,r,60)
  for ext in ['.log','.jsonl.gz']:
   f=work/(sub+ext);out=work/(name+ext)
   assert f.exists() and not out.exists()
   if ext=='.log':
    with gzip.open(str(out)+'.gz','wb',compresslevel=1) as h:h.write(f.read_bytes())
    f.unlink()
   else:f.rename(out)
  data[key]=dict(tape=sha,lane=r['lane'],label=r['label'],build=digest,user=resource.getrusage(resource.RUSAGE_CHILDREN).ru_utime-u,elapsed=time.monotonic()-t)
  summary.write_text(json.dumps(data,indent=1))
def read(label,k):
 return [json.loads(v)for v in gzip.open('orders/'+label+'/'+k+'.jsonl.gz')]
def compare():
 root=Path('orders')
 a,b=[json.loads((root/l/'manifest.json').read_text()) for l in ['before','after']]
 assert a.keys()==b.keys() and len(a)==len(cases)
 diffs=[];stats=Counter();pos=set();blocked=[];timing=[]
 def clean(x):return [u for u in x if u[0]not in ('order_verified','order_failed','turn_verified')]
 for k in sorted(a):
  assert all(a[k][f]==b[k][f] for f in ['tape','lane','label'])
  assert a[k]['build']!=b[k]['build']
  x,y=read('before',k),read('after',k)
  logs=gzip.open(root/'before'/(k+'.log.gz'),'rt').read().splitlines()
  reasons=[int(line.split()[1][1:]) for line in logs if 'Settler is stranded at' in line]
  claims=[int(line.split()[1][1:]) for line in logs if 'starts a Settler for the early city floor' in line]
  if reasons:stats['stranded games']+=1
  overlap=set(t for t in claims if any(0<t-j<=7 for j in reasons))
  if overlap:blocked.append((k,sorted(overlap)))
  stats['games']+=1
  for (i,j,u),(t,f,v) in zip(x,y,strict=True):
   assert (i,j)==(t,f)
   stats['frames']+=1
   if u==v:continue
   stats['frame differences']+=1
   if clean(u)==clean(v):continue
   pos.add(k);stats['gameplay differences']+=1
   delta=lambda p,q: [list(z)for z in (Counter(map(tuple,clean(p)))-Counter(map(tuple,clean(q)))).elements()]
   diffs.append(dict(tag=k,t=t,f=f,old=delta(u,v),new=delta(v,u)))
  timing.append([k,a[k]['user'],b[k]['user']])
 print(stats,'games changed',len(pos),'possible claims',blocked[:6],flush=True)
 for d in diffs[:10]:print(d['tag'][-7:],d['t'],d['f'],str(d['old'])[:135],str(d['new'])[:135])
 (root/'summary.json').write_text(json.dumps(dict(counts=dict(stats),changed=len(pos),overlap=blocked,diff=diffs,time=timing),indent=1))
if __name__=='__main__':
 for arg in sys.argv[1:]:
  if arg=='compare':compare()
  else:many(arg)
