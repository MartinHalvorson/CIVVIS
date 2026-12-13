from pathlib import Path
from collections import defaultdict, Counter
import subprocess as sp,random,os,json,time,sys,hashlib,itertools
from statistics import mean
d=Path(os.environ['D'])
binary=d/'diagnostic/target/ci/gene_screen'
start=121810000
dset=d/'model'
def run(key,offset,n,jobs,binary=binary,base=dset):
 dest=base/key
 dest.mkdir(parents=True,exist_ok=True)
 p=dest/(str(start+offset)+'.jsonl')
 meta=p.with_suffix('.meta')
 flags={'sources':[],'current':[],'old':['BACKFILL','NO_CREDIT'],'contact':['NO_CREDIT'],'credit':['BACKFILL'],'priorBase':[],'priorBoth':[],'priorLate':[],'priorPre':[],'priorPost':[],'pilot':[]}[key]
 args=[str(binary),'--quiet','--games',str(n),'--jobs',str(jobs),'--start-seed',str(start+offset),'--out',str(p)]
 if key.startswith('prior'): args+=['--live-genome',str(d/(key+'.txt'))]
 env={k:v for k,v in os.environ.items()if not k.startswith('TRIAL_')};env.update({'TRIAL_'+k:'1' for k in flags})
 spec=dict(args=args,flags=flags,sha=hashlib.sha256(binary.read_bytes()).hexdigest())
 if meta.exists():
  old=json.loads(meta.read_bytes());assert old==spec
 else:meta.write_text(json.dumps(spec))
 if p.exists():
  nrows=sum(1 for _ in p.open())
  if nrows==n*6+1:
   return
  raise ValueError(f'Incomplete {p}, {nrows} rows')
 print(time.strftime('%H:%M:%S',time.gmtime()),'launch',key,start+offset,n,jobs,flush=True)
 t=time.monotonic()
 with p.with_suffix('.log').open('wb')as log:
  sp.run(args,cwd=d/'diagnostic',env=env,stdout=log,stderr=log,check=True)
 counts=Counter()
 with p.open()as f:
  h=json.loads(next(f));rows=[json.loads(l)for l in f]
 assert len(rows)==n*6
 for r in rows:counts[r['victory']]+=1
 print(time.strftime('%H:%M:%S',time.gmtime()),'done',key,n,round(time.monotonic()-t,1),{k:c//6 for k,c in counts.items()},flush=True)
def get(key,base=dset):
 hdr=None;rows={}
 for p in sorted((base/key).glob('*.jsonl')):
  with p.open()as f:
   h=json.loads(next(f))
   if hdr:
    assert all(h.get(k)==v for k,v in hdr.items()if k not in ['batch','start_seed'])
   hdr=h
   for l in f:
    r=json.loads(l)
    ss=(r['seed'],r['seat'])
    assert ss not in rows;rows[ss]=r
 return hdr,rows
def validate(keys,base=dset,allow_part=False):
 groups=[get(k,base)for k in keys];header,rows=groups[0]
 seeds=set(rows)
 for k,(h,rs)in zip(keys,groups):
  assert all(h.get(field)==v for field,v in header.items()if field not in ['batch','start_seed','prior']),k
  if not k.startswith('prior')and not keys[0].startswith('prior'):assert h['prior']==header['prior']
  if not allow_part:assert rows.keys()==rs.keys()
  seeds&=set(rs)
 for ss in sorted(seeds):
  for k,(h,rs)in zip(keys,groups):
   for nm in ['seat','seed','player_target','civ']:
    assert rs[ss].get(nm)==rows[ss].get(nm),(ss,nm)
   if h['prior']==header['prior']:
    assert rs[ss]['genome']==rows[ss]['genome']
 by={s for s,_ in seeds if all((s,i)in seeds for i in range(6))}
 out={}
 for k,(h,rs) in zip(keys,groups):
  g={}
  for s in sorted(by):
   x=[rs[s,i]for i in range(6)]
   assert len({(r['winner'],r['victory'],r['turn'])for r in x})==1
   assert sum(bool(r['win'])for r in x)<=1
   g[s]=x
  out[k]=g
 return out
def status(keys):
 data=validate(keys,allow_part=True)
 for k,gs in data.items():
  print(k,len(gs),Counter(g[0]['victory']for g in gs.values()), 'target wins',Counter(r['player_target'] for x in gs.values() for r in x if r['win']))
 for k,j in itertools.combinations(keys,2):
  pairs=[(x[0]['victory'],data[j][s][0]['victory'])for s,x in data[k].items()]
  print(k,j,'n diff',sum(a!=b for a,b in pairs),'culture gained lost',sum(a!='culture'and b=='culture' for a,b in pairs),sum(a=='culture'and b!='culture'for a,b in pairs))
if __name__=='__main__':
 if sys.argv[1]=='status':status(sys.argv[2:])
 else:
  offset,n,block,jobs=map(int,sys.argv[1:5])
  for i in range(offset,offset+n,block):
   arms=sys.argv[5:].copy()
   if i!=offset:random.Random(i+start).shuffle(arms)
   for k in arms:run(k,i,min(n+offset-i,block),jobs)
