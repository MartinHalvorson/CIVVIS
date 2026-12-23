import sys,time,subprocess,os
sys.path.insert(0,'/Users/civvis/CIVVIS/tools'); import civvis_worktree_audit as A, inspect
repo='/Users/civvis/CIVVIS'; root='/Users/civvis'
src=inspect.getsource(A.audit); print('\n'.join(l for l in src.splitlines() if 'loose_audit' in l or 'known' in l))
known={os.path.realpath(p) for p in A.worktrees(repo)}
pats=['civvis-*']
t=time.time(); paths,sk=A.scan_candidates(root,list(pats),known,A.SCAN_DEPTH); print('files',len(paths),'scan s',round(time.time()-t,1),dict(sk))
t=time.time(); hs=[]
for i in range(0,len(paths),400): hs+=A.git('hash-object','--',*paths[i:i+400],repo=repo).split()
print('hashed',len(hs),round(time.time()-t,1)); t=time.time()
have=set(open('/private/tmp/claude-501/s/925671207554/scratchpad/objs.txt').read().split()); miss=[(p,h) for p,h in zip(paths,hs) if h not in have]; print('not local',len(miss),'distinct',len({h for _,h in miss}))
open('/private/tmp/claude-501/s/925671207554/scratchpad/miss.txt','w').write('\n'.join(sorted({h for _,h in miss}))+'\n')
import collections; print(collections.Counter(p[len(root)+1:].split('/')[0] for p,_ in miss).most_common(8))
