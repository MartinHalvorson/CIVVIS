from modelrun import *
from pathlib import Path
def verify_rates(header,k,key):
 genes=header['genes']
 assert genes==k['genes'] and header['families']==k['families']
 changes=json.loads((d/(key+'.changes')).read_bytes())
 sets=[{genes.index(t)for t in family.split()}for family in changes]
 assert all(len(g)==1 or {genes[i] for i in g} in list(map(set,header['families'])) for g in sets)
 allowed=set().union(*sets)
 for i in range(len(genes)):
  a,b=header['prior'][i],k['prior'][i]
  assert (b>a if i in allowed else a==b),(i,genes[i],a,b)
 for f in sets:
  assert abs(sum(header['prior'][i]for i in f)-.25)<1e-10
  assert abs(sum(k['prior'][i]for i in f)-.75)<1e-10
 return allowed
def verify_draws():
 head,x=get('current');total=0
 proof=d/'draws'
 proof.mkdir(exist_ok=True)
 for offset in [0]+list(range(3,192,21)):
  n=3 if offset==0 else 21
  variant={}
  for key in ('priorBase','priorLate','priorBoth'):
   p=proof/(key+str(start+offset))
   cmd=[d/'prior_probe','--games',str(n),'--start-seed',str(start+offset),'--quiet','--out',str(p)+'.unused','--live-genome',d/(key+'.txt')]
   res=sp.run(cmd,cwd=d/'diagnostic',stdout=sp.PIPE,stderr=sp.PIPE,env=dict(os.environ,TRIAL_DRAWS_ONLY="1"),text=True)
   if res.returncode:raise RuntimeError(res.stderr[-700:])
   lines=res.stdout.splitlines()
   hdr=json.loads(next(l[6:] for l in lines if l.startswith('TRIAL ')))
   allowed=verify_rates(head,hdr,key)
   draws={}
   for line in lines:
    if not line.startswith('BITS '):continue
    _,g,b,genome=line.split()
    assert len(genome)==len(head['genes'])
    s=(int(g)+start+offset,int(b))
    if key=='priorBase':
     if s in x:assert genome==x[s]['genome']
    else:
     ctrl=variant['priorBase'][s]
     assert all(t==z or (i in allowed and z=='1')for i,(t,z)in enumerate(zip(ctrl,genome)))
    assert s not in draws
    draws[s]=genome
   assert len(draws)==n*6
   variant[key]=draws
   p.write_text('\n'.join(draws[s] for s in sorted(draws))+'\n')
   total+=len(draws)
  print(start+offset,n,'profiles verified',total,flush=True)
 (d/'draws.ok').write_text(hashlib.sha256((d/'prior_probe').read_bytes()).hexdigest()+'\n')
if __name__=='__main__':verify_draws()
