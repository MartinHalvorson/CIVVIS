# run the audit read-only, logging what each git call costs
import sys,time,subprocess,os,collections
os.environ['GIT_NO_LAZY_FETCH']='1'
sys.path.insert(0,sys.argv[1]); import civvis_worktree_audit as A
T=collections.defaultdict(lambda:[0,0.0,0.0]); real=subprocess.run; t00=time.time()
def run(cmd,*a,**k):
    t=time.time()
    try: return real(cmd,*a,**k)
    finally:
        d=time.time()-t; c=[x for x in cmd if not x.startswith('/') and x not in('git','-C','-c','gc.auto=0')]; r=T[' '.join(c[:2])[:60]]; r[0]+=1; r[1]+=d; r[2]=max(r[2],d)
A.subprocess.run=run
f=A.audit('/Users/civvis/CIVVIS',30,False,'/Users/civvis') 
print('findings',len(f),'total s',round(time.time()-t00,1))
for k,(n,s,m) in sorted(T.items(),key=lambda x:-x[1][1])[:14]: print(f'{s:8.1f}s  {n:5} calls  worst {m:6.1f}s  {k}')
