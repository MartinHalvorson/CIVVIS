from package_study import *
from victory_gene_recovery import read as games
import os
from pilot import normalize
def verify():
 pairs=[]
 for l in ('science','culture'):
  dest=d/'early'/l
  a=read(dest/'base.json')
  x=games(dest/'base.jsonl')
  seeds=[121285000,121285001]
  dst=d/(l+'-full-early.jsonl')
  cmd=a['cmd'].copy()
  assert Path(cmd[0])==d/'quick'
  cmd[0]=str(d/'race')
  assert full(d/'race')==read(out/'binaries.json')['release']
  env=dict(os.environ,CIVVIS_COMMIT=a['commit'])
  env.pop('QUICK_STOP',None)
  if not dst.exists():
   subprocess.run(cmd+['--seeds',','.join(map(str,seeds)),'--jobs','2','--out',str(dst)],check=True,env=env)
  b=games(dst)
  assert sorted(b)==seeds
  for s in seeds:
   def snapshot(r):
    z=normalize(r)
    v={k:z[k]for k in ('arm','seed','civs','seat','commit','shape','field','play_on','difficulty','barbarians','victories')}
    v['marks']={k:m for k,m in z['marks'].items()if int(k)<=125}
    return v
   y,z=snapshot(x[s]),snapshot(b[s])
   assert y==z and '125'in y['marks']
   pairs.append(dict(test='early',lane=l,arm='base',seed=s,old_sha256=digest(y),observed_sha256=digest(z)))
   print(l,'through 125 verified',s,flush=True)
 dump_csv(d/'short-check.csv',pairs)
if __name__=='__main__':verify()
