# seedscan.py N KEY TEST FIRSTSEED BINARY,WORKTREE …: share of seeds on which a fixture test passes
import subprocess,sys,os
from concurrent.futures import ThreadPoolExecutor
N,key,test,first=int(sys.argv[1]),sys.argv[2],sys.argv[3],int(sys.argv[4])
def one(a):
    b,w,s=a; return '1 passed' in subprocess.run(['nice','-n','5',b,test],cwd=w,env=dict(os.environ,**{'CIVVIS_FIXTURE_SEED_'+key:str(s)}),capture_output=True,text=True).stdout
for x in sys.argv[5:]:
    b,w=x.split(',')
    with ThreadPoolExecutor(8) as p: r=list(p.map(one,[(b,w,first+i) for i in range(N)]))
    print(w.split('/')[-1],test,sum(r),'of',N,'first passing',[first+i for i,k in enumerate(r) if k][:4],flush=True)
