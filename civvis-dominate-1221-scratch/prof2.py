import sys,time,os,collections
sys.path.insert(0,'/Users/civvis/civvis-worktree-sweep-reads-less-f362/tools')
import civvis_worktree_audit as A
t=collections.Counter(); n=collections.Counter()
def wrap(name):
    f=getattr(A,name)
    def g(*a,**k):
        s=time.time()
        try: return f(*a,**k)
        finally: t[name]+=time.time()-s; n[name]+=1
    setattr(A,name,g)
for x in ('snapshot','push_wip_all','newest_edit','missing_from_github','saved_snapshots','untracked_work','seed_index'): wrap(x)
s=time.time(); rows=A.audit('/Users/civvis/CIVVIS',30,True); print('worktrees part',round(time.time()-s,1),'s',{k:(n[k],round(v,1)) for k,v in t.items()})
print(collections.Counter(r['kind'] for r in rows), 'not saved', [r['path'].split('/')[-1] for r in rows if r['kind'].startswith('DIRTY') and not r.get('saved')])
