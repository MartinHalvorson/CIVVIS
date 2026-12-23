# auditprof.py: the worktree audit as the sync runs it, minus --rescue, with every git call and slow step timed
import sys,time,collections
sys.path.insert(0,sys.argv[1]+'/tools'); import civvis_worktree_audit as a
T=collections.Counter(); N=collections.Counter()
def wrap(name,key=lambda *x,**k:''):
    f=getattr(a,name)
    def g(*x,**k):
        s=time.time()
        try: return f(*x,**k)
        finally: q=name+key(*x,**k); T[q]+=time.time()-s; N[q]+=1
    setattr(a,name,g)
wrap('git',lambda *x,**k:' '+' '.join(x[:2])[:40] if x[0] in('rev-parse','status','for-each-ref') else ' '+x[0])
for n in ('newest_edit','loose_audit','on_github','worktrees'): wrap(n)
s=time.time(); r=a.audit('/Users/civvis/CIVVIS',120,False,'/Users/civvis'); print('total',round(time.time()-s,1),'findings',len(r))
for k,v in T.most_common(16): print(f'{v:8.1f}s {N[k]:6} {k}')
