from modelrun import *
def probe(key,offset,n,jobs):
 run(key,offset,n,jobs,binary=d/'prior_probe')
def verify(key,complete=False):
 h,x=get('current'); k,y=get(key)
 assert all(h[f]==k[f]for f in h if f not in ['build','prior','start_seed','batch']),[(f,str(k[f])[:50])for f in h if f not in ['build','prior','start_seed','batch']and h[f]!=k[f]]
 assert h['build']['genes_sha256']==k['build']['genes_sha256']
 genes=h['genes']
 from prior_draw_check import verify_rates
 allowed=verify_rates(h,k,key)
 if complete:assert y.keys()<=x.keys()
 sample=sorted(x.keys()&y.keys())
 changes=[]
 for s in sample:
  a,b=x[s],y[s]
  case=str(s[0]-b['game'])
  for name,row in [('priorBase',a),(key,b)]:
   code=(d/'draws'/(name+case)).read_text().splitlines()[row['game']*6+row['seat']]
   assert code==row['genome'],(name,case,s)
  assert all(a.get(f)==b.get(f)for f in ['seat','seed','game','civ','player_target']),(s,a['seed'],b['seed'])
  if key=='priorBase':
   for f in a:
    if f not in ('secs','cpu_secs'):assert a[f]==b[f],(s,f,str(a[f])[:95],str(b[f])[:95])
  ga,gb=a['genome'],b['genome']
  assert len(ga)==len(gb)==len(genes)
  diff={i for i in range(len(ga)) if ga[i]!=gb[i]}
  assert diff<=allowed and all(ga[i]=='0' and gb[i]=='1' for i in diff), (s,[genes[i]for i in diff-allowed][:12])
  changes.append(len(diff))
 print(key,'matched',len(sample),'avg added',round(mean(changes),2)if changes else None,flush=True)
 seeds=sorted(s for s,i in sample if i==0 and all((s,j)in y and(s,j)in x for j in range(6)))
 for lane in ['science','culture','diplomatic']:
  n0=n1=better=worse=0
  for s in seeds:
   a=x[s,0]['victory']==lane;b=y[s,0]['victory']==lane
   n0+=a;n1+=b;better+=b and not a;worse+=a and not b
  print(lane,len(seeds),n0,'->',n1,'gain lost',better,worse,flush=True)
 return seeds
if __name__=='__main__':
 mode=sys.argv[1];args=sys.argv[2:]
 if mode=='status':
  for key in args:verify(key)
 if mode=='smoke':
  for key in ['priorBase']+args:
   probe(key,0,3,3)
   assert len(verify(key,True))>=3
 if mode=='run':
  n=int(args[0]);jobs=int(args[1]);keys=args[2:]
  assert (n-3)%21==0
  for key in keys:assert len(verify(key))>=3
  for i in range(3,n,21):
   for key in keys:
    if (d/'priors.jobs').exists(): jobs=int((d/'priors.jobs').read_text())
    probe(key,i,21,jobs);verify(key)
