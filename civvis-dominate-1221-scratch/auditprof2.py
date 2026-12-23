import sys,time,subprocess,os
sys.path.insert(0,'/Users/civvis/CIVVIS/tools'); import civvis_worktree_audit as A
repo='/Users/civvis/CIVVIS'; t=time.time()
trees=A.worktrees(repo); print('worktrees',len(trees),round(time.time()-t,1))
import inspect; src=inspect.getsource(A.main) if hasattr(A,'main') else ''
print([l for l in src.splitlines() if 'loose' in l or 'scan' in l][:20])
